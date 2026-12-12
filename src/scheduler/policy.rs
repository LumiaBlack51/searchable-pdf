use serde::{Deserialize, Serialize};

use super::{load::SystemLoad, power::PowerState};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunMode {
    Auto,
    PowerSaver,
    Balanced,
    Fast,
}

impl RunMode {
    pub const ALL: [RunMode; 4] = [
        RunMode::Auto,
        RunMode::PowerSaver,
        RunMode::Balanced,
        RunMode::Fast,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "自动",
            Self::PowerSaver => "省电",
            Self::Balanced => "均衡",
            Self::Fast => "极速",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OcrPolicy {
    pub jobs: usize,
    pub nice: i32,
    pub ionice_class: Option<u8>,
    pub ionice_level: Option<u8>,
    pub should_warn_user: bool,
    pub warning_message: Option<String>,
}

pub fn resolve_policy(
    mode: RunMode,
    power_state: PowerState,
    load: SystemLoad,
    available_parallelism: usize,
    auto_power_policy: bool,
) -> OcrPolicy {
    let mode = match mode {
        RunMode::Auto if !auto_power_policy => RunMode::Balanced,
        other => other,
    };
    let cpus = available_parallelism.max(1);
    let mut policy = match mode {
        RunMode::Auto => match power_state {
            PowerState::Battery => OcrPolicy {
                jobs: 1,
                nice: 10,
                ionice_class: Some(3),
                ionice_level: None,
                should_warn_user: false,
                warning_message: None,
            },
            PowerState::AC => OcrPolicy {
                jobs: cpus.clamp(2, 3),
                nice: 5,
                ionice_class: Some(2),
                ionice_level: Some(6),
                should_warn_user: false,
                warning_message: None,
            },
            PowerState::Unknown => OcrPolicy {
                jobs: cpus.min(2),
                nice: 5,
                ionice_class: Some(2),
                ionice_level: Some(7),
                should_warn_user: false,
                warning_message: None,
            },
        },
        RunMode::PowerSaver => OcrPolicy {
            jobs: 1,
            nice: 10,
            ionice_class: Some(3),
            ionice_level: None,
            should_warn_user: false,
            warning_message: None,
        },
        RunMode::Balanced => OcrPolicy {
            jobs: cpus.min(2),
            nice: 5,
            ionice_class: Some(2),
            ionice_level: Some(6),
            should_warn_user: false,
            warning_message: None,
        },
        RunMode::Fast => OcrPolicy {
            jobs: cpus.min(4),
            nice: 0,
            ionice_class: None,
            ionice_level: None,
            should_warn_user: power_state == PowerState::Battery,
            warning_message: (power_state == PowerState::Battery)
                .then(|| "极速模式会明显增加功耗".to_string()),
        },
    };

    if load == SystemLoad::High && mode != RunMode::Fast {
        policy.jobs = policy.jobs.saturating_sub(1).max(1);
    }

    policy
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabling_auto_power_uses_balanced_including_load_adjustment() {
        for power in [PowerState::Battery, PowerState::AC, PowerState::Unknown] {
            for load in [SystemLoad::Low, SystemLoad::High] {
                assert_eq!(
                    resolve_policy(RunMode::Auto, power, load, 8, false),
                    resolve_policy(RunMode::Balanced, power, load, 8, true)
                );
            }
        }
        let jobs = |auto| {
            resolve_policy(RunMode::Auto, PowerState::Battery, SystemLoad::Low, 8, auto).jobs
        };
        assert_eq!(jobs(true), 1);
        assert_eq!(jobs(false), 2);
    }

    #[test]
    fn auto_power_setting_leaves_manual_modes_and_warnings_alone() {
        for mode in [RunMode::PowerSaver, RunMode::Balanced, RunMode::Fast] {
            let policy = |auto| resolve_policy(mode, PowerState::Battery, SystemLoad::Low, 8, auto);
            assert_eq!(policy(false), policy(true));
            assert_eq!(policy(false).should_warn_user, mode == RunMode::Fast);
        }
    }
}
