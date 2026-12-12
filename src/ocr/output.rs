use std::{
    fs::Permissions,
    io::{ErrorKind, Read},
    os::unix::fs::PermissionsExt,
    path::Path,
};

use tempfile::{Builder, NamedTempFile, TempDir};

use crate::error::{AppError, validate_input_output};

// OCRmyPDF opens its output by name. Give it a private directory on the
// destination filesystem and never pass it the user's final path.
pub(super) struct StagedOutput {
    file: NamedTempFile,
    _dir: TempDir,
}

impl StagedOutput {
    pub fn create(input: &Path, output: &Path) -> Result<Self, AppError> {
        validate_input_output(input, output)?;
        let parent = output.parent().ok_or(AppError::OutputPermissionDenied)?;
        let dir = Builder::new()
            .prefix(".searchable-pdf-")
            .permissions(Permissions::from_mode(0o700))
            .tempdir_in(parent)
            .map_err(|err| match err.kind() {
                ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => {
                    AppError::OutputPermissionDenied
                }
                _ => err.into(),
            })?;
        let file = Builder::new().suffix(".pdf").tempfile_in(dir.path())?;
        Ok(Self { file, _dir: dir })
    }

    pub fn path(&self) -> &Path {
        self.file.path()
    }

    pub fn publish(self, output: &Path) -> Result<(), AppError> {
        // OCRmyPDF checks PDF structure. Also require that our original file
        // still exists, contains PDF data and can be flushed before publication.
        let mut header = [0; 5];
        let mut actual = self.file.reopen()?;
        if actual.metadata()?.len() <= 5 {
            return Err(AppError::InvalidOutput);
        }
        actual.read_exact(&mut header)?;
        if &header != b"%PDF-" {
            return Err(AppError::InvalidOutput);
        }
        actual.sync_all()?;
        self.file.persist_noclobber(output).map_err(|err| {
            if err.error.kind() == ErrorKind::AlreadyExists {
                AppError::OutputAlreadyExists
            } else {
                err.error.into()
            }
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink, path::PathBuf};

    const PDF: &[u8] = b"%PDF-1.7\n%%EOF\n";

    fn fixture() -> (TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("input.pdf");
        let output = dir.path().join("result.pdf");
        fs::write(&input, b"original").unwrap();
        (dir, input, output)
    }

    #[test]
    fn old_probe_path_is_never_touched() {
        for linked in [false, true] {
            let (dir, input, output) = fixture();
            let probe = dir.path().join(".searchable-pdf-write-test");
            if linked {
                fs::hard_link(&input, &probe).unwrap();
            } else {
                fs::write(&probe, b"original").unwrap();
            }
            let staged = StagedOutput::create(&input, &output).unwrap();
            fs::write(staged.path(), PDF).unwrap();
            assert!(!output.exists());
            staged.publish(&output).unwrap();
            assert_eq!(fs::read(&output).unwrap(), PDF);
            assert_eq!(fs::read(&probe).unwrap(), b"original");
            assert_eq!(fs::read(&input).unwrap(), b"original");
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3);
        }
    }

    #[test]
    fn preserve_existing_and_late_arriving_destinations() {
        let (dir, input, output) = fixture();
        let staged = StagedOutput::create(&input, &output).unwrap();
        fs::write(staged.path(), PDF).unwrap();
        fs::write(&output, b"keep").unwrap();
        assert!(matches!(
            staged.publish(&output),
            Err(AppError::OutputAlreadyExists)
        ));
        assert!(matches!(
            StagedOutput::create(&input, &output),
            Err(AppError::OutputAlreadyExists)
        ));
        assert_eq!(fs::read(&output).unwrap(), b"keep");
        let link = dir.path().join("dangling.pdf");
        symlink("missing", &link).unwrap();
        assert!(matches!(
            StagedOutput::create(&input, &link),
            Err(AppError::OutputAlreadyExists)
        ));
        assert!(link.is_symlink());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3);
    }

    #[test]
    fn failed_and_cancelled_outputs_leave_no_files() {
        let (dir, input, output) = fixture();
        for data in [b"".as_slice(), b"invalid"] {
            let staged = StagedOutput::create(&input, &output).unwrap();
            fs::write(staged.path(), data).unwrap();
            assert!(matches!(
                staged.publish(&output),
                Err(AppError::InvalidOutput)
            ));
        }
        let lost = StagedOutput::create(&input, &output).unwrap();
        fs::remove_file(lost.path()).unwrap();
        assert!(matches!(lost.publish(&output), Err(AppError::Io(_))));
        let staged = StagedOutput::create(&input, &output).unwrap();
        fs::write(staged.path(), PDF).unwrap();
        drop(staged);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        assert_eq!(fs::read(&input).unwrap(), b"original");
    }

    #[test]
    fn read_only_directory_cannot_stage_output() {
        if rustix::process::geteuid().is_root() {
            return;
        }
        let (dir, input, output) = fixture();
        fs::set_permissions(dir.path(), Permissions::from_mode(0o500)).unwrap();
        let result = StagedOutput::create(&input, &output);
        fs::set_permissions(dir.path(), Permissions::from_mode(0o700)).unwrap();
        assert!(matches!(result, Err(AppError::OutputPermissionDenied)));
        assert!(!output.exists());
    }
}
