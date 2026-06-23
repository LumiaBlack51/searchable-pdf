use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

use serde::{Deserialize, Serialize};

use crate::scheduler::policy::RunMode;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExistingTextMode {
    #[default]
    Skip,
    Redo,
    Force,
}

impl ExistingTextMode {
    pub const ALL: [Self; 3] = [Self::Skip, Self::Redo, Self::Force];

    pub fn label(self) -> &'static str {
        match self {
            Self::Skip => "跳过已有文本",
            Self::Redo => "重做 OCR 文字层",
            Self::Force => "强制 OCR",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AdvancedOptions {
    pub keep_original_appearance: bool,
    pub selection_friendly_text: bool,
    pub existing_text_mode: ExistingTextMode,
    pub rotate_pages: bool,
    pub deskew: bool,
}

impl Default for AdvancedOptions {
    fn default() -> Self {
        Self {
            keep_original_appearance: true,
            selection_friendly_text: true,
            existing_text_mode: ExistingTextMode::Skip,
            rotate_pages: false,
            deskew: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub default_output_dir: PathBuf,
    pub default_language: String,
    pub default_run_mode: RunMode,
    pub auto_power_policy: bool,
    pub advanced: AdvancedOptions,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            default_output_dir: default_download_dir(),
            default_language: "eng+chi_sim".to_string(),
            default_run_mode: RunMode::Auto,
            auto_power_policy: true,
            advanced: AdvancedOptions::default(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SharedConfig(Rc<RefCell<AppConfig>>);

impl SharedConfig {
    pub fn load() -> Self {
        let config = config_path()
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|contents| toml::from_str::<AppConfig>(&contents).ok())
            .unwrap_or_default();

        Self(Rc::new(RefCell::new(config)))
    }

    pub fn get(&self) -> AppConfig {
        self.0.borrow().clone()
    }

    pub fn update(&self, mutate: impl FnOnce(&mut AppConfig)) {
        mutate(&mut self.0.borrow_mut());
        if let Err(err) = self.save() {
            eprintln!("Failed to save config: {err}");
        }
    }

    pub fn save(&self) -> Result<(), std::io::Error> {
        let Some(path) = config_path() else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let data = toml::to_string_pretty(&*self.0.borrow()).map_err(std::io::Error::other)?;
        fs::write(path, data)
    }
}

pub fn default_download_dir() -> PathBuf {
    dirs::download_dir()
        .or_else(|| dirs::home_dir().map(|home| home.join("Downloads")))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("searchable-pdf").join("config.toml"))
}

pub fn output_path_for(input: &Path, output_dir: &Path) -> PathBuf {
    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("output");
    output_dir.join(format!("{stem}_searchable.pdf"))
}
