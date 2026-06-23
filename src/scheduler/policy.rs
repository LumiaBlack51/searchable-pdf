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
) -> OcrPolicy {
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
