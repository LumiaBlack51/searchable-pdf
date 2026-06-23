use std::{fs, path::Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerState {
    AC,
    Battery,
    Unknown,
}

impl PowerState {
    pub fn label(self) -> &'static str {
        match self {
            Self::AC => "已接入电源：推荐均衡",
            Self::Battery => "电池供电：推荐省电",
            Self::Unknown => "电源状态未知：使用均衡",
        }
    }
}

pub fn detect_power_state() -> PowerState {
    detect_power_state_at(Path::new("/sys/class/power_supply"))
}

pub fn detect_power_state_at(root: &Path) -> PowerState {
    let Ok(entries) = fs::read_dir(root) else {
        return PowerState::Unknown;
    };

    let mut saw_battery_discharging = false;

    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };

        if matches_ac_name(name) && read_trimmed(path.join("online")).as_deref() == Some("1") {
            return PowerState::AC;
        }

        if name.starts_with("BAT")
            && read_trimmed(path.join("status"))
                .map(|status| status.eq_ignore_ascii_case("Discharging"))
                .unwrap_or(false)
        {
            saw_battery_discharging = true;
        }
    }

    if saw_battery_discharging {
        PowerState::Battery
    } else {
        PowerState::Unknown
    }
}

fn matches_ac_name(name: &str) -> bool {
    name.starts_with("AC") || name.starts_with("ADP") || name.starts_with("Mains")
}

fn read_trimmed(path: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|value| value.trim().to_string())
}
