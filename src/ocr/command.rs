use std::{ffi::OsString, path::Path, process::Command};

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
    pub args: Vec<OsString>,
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
            let arg = arg.to_string_lossy();
            if arg.contains(' ') {
                format!("\"{arg}\"")
            } else {
                arg.into_owned()
            }
        }));
        parts.join(" ")
    }
}

pub fn build_ocr_command(input: &Path, output: &Path, options: &OcrOptions) -> PreparedCommand {
    let optimization = if options.advanced.keep_original_appearance {
        "0"
    } else {
        "1"
    };
    let mut ocr_args: Vec<OsString> = vec![
        "-l".into(),
        options.language.as_str().into(),
        "--output-type".into(),
        "pdf".into(),
        "--jobs".into(),
        options.policy.jobs.to_string().into(),
        "--optimize".into(),
        optimization.into(),
    ];

    if options.advanced.selection_friendly_text && is_hocr_safe_language(&options.language) {
        ocr_args.push("--pdf-renderer".into());
        ocr_args.push("hocr".into());
    }
    if options.advanced.rotate_pages {
        ocr_args.push("--rotate-pages".into());
    }
    if options.advanced.deskew {
        ocr_args.push("--deskew".into());
    }
    match options.advanced.existing_text_mode {
        ExistingTextMode::Skip => ocr_args.push("--skip-text".into()),
        ExistingTextMode::Redo => ocr_args.push("--redo-ocr".into()),
        ExistingTextMode::Force => ocr_args.push("--force-ocr".into()),
    }

    ocr_args.push(input.into());
    ocr_args.push(output.into());

    wrap_for_linux_scheduling(ocr_args, options)
}

fn wrap_for_linux_scheduling(ocr_args: Vec<OsString>, options: &OcrOptions) -> PreparedCommand {
    let mut args = Vec::new();

    if let (Some(ionice_class), true) = (options.policy.ionice_class, command_exists("ionice")) {
        args.push("-c".into());
        args.push(ionice_class.to_string().into());
        if let Some(level) = options.policy.ionice_level {
            args.push("-n".into());
            args.push(level.to_string().into());
        }
        args.push("nice".into());
        args.push("-n".into());
        args.push(options.policy.nice.to_string().into());
        args.push("ocrmypdf".into());
        args.extend(ocr_args);
        PreparedCommand {
            program: "ionice".to_string(),
            args,
        }
    } else if options.policy.nice != 0 && command_exists("nice") {
        args.push("-n".into());
        args.push(options.policy.nice.to_string().into());
        args.push("ocrmypdf".into());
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scheduler::{
        load::SystemLoad,
        policy::{RunMode, resolve_policy},
        power::PowerState,
    };

    fn options() -> OcrOptions {
        OcrOptions {
            language: "eng".into(),
            advanced: AdvancedOptions::default(),
            policy: resolve_policy(RunMode::Fast, PowerState::AC, SystemLoad::Low, 4, true),
        }
    }

    #[test]
    fn appearance_controls_only_optimization() {
        let mut opts = options();
        opts.advanced.rotate_pages = true;
        opts.advanced.deskew = true;
        opts.advanced.existing_text_mode = ExistingTextMode::Force;
        let build = |opts: &OcrOptions| {
            build_ocr_command(Path::new("in.pdf"), Path::new("out.pdf"), opts).args
        };
        let mut expected = build(&opts);
        for flag in ["--rotate-pages", "--deskew", "--force-ocr"] {
            assert!(expected.iter().any(|arg| arg == flag));
        }
        let level = expected.iter().position(|arg| arg == "--optimize").unwrap() + 1;
        assert_eq!(expected[level], "0");
        opts.advanced.keep_original_appearance = false;
        expected[level] = "1".into();
        assert_eq!(build(&opts), expected);
    }

    #[cfg(unix)]
    #[test]
    fn command_preserves_non_utf8_path_bytes() {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

        let input = OsStr::from_bytes(b"/tmp/\xff.pdf");
        let output = OsStr::from_bytes(b"/tmp/\xfe/result.pdf");
        let command = build_ocr_command(input.as_ref(), output.as_ref(), &options()).to_command();
        let args = command.get_args().collect::<Vec<_>>();
        assert!(args.ends_with(&[input, output]));
    }
}
