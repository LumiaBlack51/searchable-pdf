use std::{
    collections::BTreeSet,
    process::{Command, Stdio},
};

#[derive(Debug, Clone)]
pub struct DependencyReport {
    pub ocrmypdf_found: bool,
    pub tesseract_found: bool,
    pub languages: BTreeSet<String>,
}

impl DependencyReport {
    pub fn check() -> Self {
        let ocrmypdf_found = command_exists("ocrmypdf");
        let tesseract_found = command_exists("tesseract");
        let languages = if tesseract_found {
            tesseract_languages()
        } else {
            BTreeSet::new()
        };

        Self {
            ocrmypdf_found,
            tesseract_found,
            languages,
        }
    }

    pub fn has_language_expr(&self, expr: &str) -> bool {
        expr.split('+')
            .map(str::trim)
            .filter(|lang| !lang.is_empty())
            .all(|lang| self.languages.contains(lang))
    }

    pub fn missing_language_expr(&self, expr: &str) -> Vec<String> {
        expr.split('+')
            .map(str::trim)
            .filter(|lang| !lang.is_empty())
            .filter(|lang| !self.languages.contains(*lang))
            .map(ToOwned::to_owned)
            .collect()
    }

    pub fn install_hint(&self) -> String {
        let mut packages = vec!["ocrmypdf", "tesseract-ocr-eng"];
        if !self.languages.contains("chi_sim") {
            packages.push("tesseract-ocr-chi-sim");
        }
        if !self.languages.contains("chi_tra") {
            packages.push("tesseract-ocr-chi-tra");
        }
        if !self.languages.contains("jpn") {
            packages.push("tesseract-ocr-jpn");
        }
        format!("sudo apt install {}", packages.join(" "))
    }
}

fn tesseract_languages() -> BTreeSet<String> {
    let Ok(output) = Command::new("tesseract")
        .arg("--list-langs")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
    else {
        return BTreeSet::new();
    };

    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .filter(|line| !line.starts_with("List of available languages"))
        .map(ToOwned::to_owned)
        .collect()
}

fn command_exists(command: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|path| path.join(command).is_file()))
        .unwrap_or(false)
}
