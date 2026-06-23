use std::fs;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemLoad {
    Low,
    Medium,
    High,
    Unknown,
}

pub fn detect_system_load() -> SystemLoad {
    let Some(load) = read_one_minute_load() else {
        return SystemLoad::Unknown;
    };
    classify_load(load, available_parallelism())
}

pub fn available_parallelism() -> usize {
    std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(2)
        .max(1)
}

fn read_one_minute_load() -> Option<f32> {
    let contents = fs::read_to_string("/proc/loadavg").ok()?;
    contents.split_whitespace().next()?.parse().ok()
}

fn classify_load(load: f32, cpus: usize) -> SystemLoad {
    let cpus = cpus.max(1) as f32;
    let ratio = load / cpus;
    if ratio < 0.45 {
        SystemLoad::Low
    } else if ratio < 0.85 {
        SystemLoad::Medium
    } else {
        SystemLoad::High
    }
}
