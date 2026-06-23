use std::{
    path::{Path, PathBuf},
    process::Command,
};

use crate::{
    config::{AdvancedOptions, ExistingTextMode},
    scheduler::policy::OcrPolicy,
};

#[derive(Debug, Clone)]
pub struct OcrOptions {
    pub language: String,
    pub advanced: AdvancedOptions,
    pub policy: OcrPolicy,
}

#[derive(Debug, Clone)]
pub struct PreparedCommand {
    pub program: String,
    pub args: Vec<String>,
}

impl PreparedCommand {
    pub fn to_command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command.args(&self.args);
        command
    }

    pub fn display(&self) -> String {
        let mut parts = vec![self.program.clone()];
        parts.extend(self.args.iter().map(|arg| {
            if arg.contains(' ') {
                format!("\"{arg}\"")
            } else {
                arg.clone()
            }
        }));
        parts.join(" ")
    }
}

pub fn build_ocr_command(input: &Path, output: &Path, options: &OcrOptions) -> PreparedCommand {
    let mut ocr_args = vec![
        "-l".to_string(),
        options.language.clone(),
        "--output-type".to_string(),
        "pdf".to_string(),
        "--jobs".to_string(),
        options.policy.jobs.to_string(),
    ];

    if options.advanced.selection_friendly_text && is_hocr_safe_language(&options.language) {
        ocr_args.push("--pdf-renderer".to_string());
        ocr_args.push("hocr".to_string());
    }
    if options.advanced.rotate_pages {
        ocr_args.push("--rotate-pages".to_string());
    }
    if options.advanced.deskew {
        ocr_args.push("--deskew".to_string());
    }
    match options.advanced.existing_text_mode {
        ExistingTextMode::Skip => ocr_args.push("--skip-text".to_string()),
        ExistingTextMode::Redo => ocr_args.push("--redo-ocr".to_string()),
        ExistingTextMode::Force => ocr_args.push("--force-ocr".to_string()),
    }

    ocr_args.push(path_arg(input));
    ocr_args.push(path_arg(output));

    wrap_for_linux_scheduling(ocr_args, options)
}

fn wrap_for_linux_scheduling(ocr_args: Vec<String>, options: &OcrOptions) -> PreparedCommand {
    let mut args = Vec::new();

    if let (Some(ionice_class), true) = (options.policy.ionice_class, command_exists("ionice")) {
        args.push("-c".to_string());
        args.push(ionice_class.to_string());
        if let Some(level) = options.policy.ionice_level {
            args.push("-n".to_string());
            args.push(level.to_string());
        }
        args.push("nice".to_string());
        args.push("-n".to_string());
        args.push(options.policy.nice.to_string());
        args.push("ocrmypdf".to_string());
        args.extend(ocr_args);
        PreparedCommand {
            program: "ionice".to_string(),
            args,
        }
    } else if options.policy.nice != 0 && command_exists("nice") {
        args.push("-n".to_string());
        args.push(options.policy.nice.to_string());
        args.push("ocrmypdf".to_string());
        args.extend(ocr_args);
        PreparedCommand {
            program: "nice".to_string(),
            args,
        }
    } else {
        PreparedCommand {
            program: "ocrmypdf".to_string(),
            args: ocr_args,
        }
    }
}

fn path_arg(path: &Path) -> String {
    PathBuf::from(path).to_string_lossy().to_string()
}

fn is_hocr_safe_language(language: &str) -> bool {
    !language
        .split('+')
        .map(str::trim)
        .any(|lang| matches!(lang, "chi_sim" | "chi_tra" | "jpn"))
}

fn command_exists(command: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|path| path.join(command).is_file()))
        .unwrap_or(false)
}
