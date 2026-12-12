use std::{
    io::{BufRead, BufReader, Read},
    os::unix::process::{CommandExt, ExitStatusExt},
    path::PathBuf,
    process::{Child, ExitStatus, Stdio},
    sync::{
        LazyLock,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, Sender},
    },
    thread,
    time::Duration,
};

use rustix::process::{Pid, Signal, kill_process_group};

pub use super::queue::JobController;
use super::{output::StagedOutput, queue::JobQueue};

use crate::{
    error::{AppError, classify_ocr_failure},
    ocr::{
        command::{OcrOptions, build_ocr_command},
        dependency_check::DependencyReport,
        progress::{ParsedProgress, parse_progress_line},
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobStatus {
    Waiting,
    Processing,
    Completed,
    Cancelled,
    Failed,
}

impl JobStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Waiting => "等待中",
            Self::Processing => "处理中",
            Self::Completed => "已完成",
            Self::Cancelled => "已取消",
            Self::Failed => "失败",
        }
    }
}

#[derive(Debug, Clone)]
pub struct OcrJob {
    pub id: u64,
    pub input: PathBuf,
    pub output: PathBuf,
    pub language: String,
    pub options: OcrOptions,
}

#[derive(Debug)]
pub enum JobEvent {
    Started { command_line: String },
    Log(String),
    Progress(ParsedProgress),
    Finished,
    Failed(AppError),
    Cancelled,
}

static JOBS: LazyLock<JobQueue> = LazyLock::new(JobQueue::default);

pub fn start_job(
    mut job: OcrJob,
    deps: DependencyReport,
) -> Result<(JobController, Receiver<JobEvent>), AppError> {
    // Reserve the same key for different aliases of the output directory.
    // Do not resolve the final component, which may itself be a symlink.
    let parent = job
        .output
        .parent()
        .ok_or(AppError::OutputPermissionDenied)?;
    let name = job
        .output
        .file_name()
        .ok_or(AppError::OutputPermissionDenied)?;
    job.output = parent.canonicalize()?.join(name);
    JOBS.submit(job.output.clone(), move |cancel, tx| {
        run_job(job, deps, cancel, tx)
    })
}

fn run_job(
    job: OcrJob,
    deps: DependencyReport,
    cancel: &AtomicBool,
    tx: &Sender<JobEvent>,
) -> Result<(), AppError> {
    if cancel.load(Ordering::Acquire) {
        return Err(AppError::Cancelled);
    }
    if !deps.ocrmypdf_found {
        return Err(AppError::MissingOcrmypdf);
    }
    if !deps.tesseract_found {
        return Err(AppError::MissingTesseract);
    }
    if !deps.has_language_expr(&job.language) {
        let missing = deps.missing_language_expr(&job.language).join("+");
        return Err(AppError::MissingLanguagePack(missing));
    }
    let staged = StagedOutput::create(&job.input, &job.output)?;
    let prepared = build_ocr_command(&job.input, staged.path(), &job.options);
    // Keep backend scratch files scoped to the job even on forced cancellation.
    let scratch = tempfile::tempdir()?;
    let mut command = prepared.to_command();
    command
        .env("TMPDIR", scratch.path())
        .process_group(0)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if cancel.load(Ordering::Acquire) {
        return Err(AppError::Cancelled);
    }
    let mut child = command.spawn()?;
    let _ = tx.send(JobEvent::Started {
        command_line: prepared.display(),
    });
    let stdout = pipe_logs(child.stdout.take().unwrap(), tx.clone());
    let stderr = pipe_logs(child.stderr.take().unwrap(), tx.clone());

    let status = wait_for_child(&mut child, cancel, tx, |child| {
        kill_process_group(Pid::from_child(child), Signal::KILL).map_err(Into::into)
    });
    let out = stdout.join().unwrap_or_default();
    let err = stderr.join().unwrap_or_default();
    let status = status?;
    if !status.success() {
        return Err(classify_ocr_failure(&format!("{status}\n{err}{out}")));
    }
    staged.publish(&job.output)
}

fn pipe_logs(
    stream: impl Read + Send + 'static,
    tx: Sender<JobEvent>,
) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut log = String::new();
        for line in BufReader::new(stream).split(b'\n').map_while(Result::ok) {
            let line = String::from_utf8_lossy(&line);
            log.push_str(&line);
            log.push('\n');
            let parsed = parse_progress_line(&line);
            let _ = tx.send(JobEvent::Log(line.into_owned()));
            if parsed != ParsedProgress::Indeterminate {
                let _ = tx.send(JobEvent::Progress(parsed));
            }
        }
        log
    })
}

fn wait_for_child(
    child: &mut Child,
    cancel: &AtomicBool,
    tx: &Sender<JobEvent>,
    terminate: impl FnOnce(&Child) -> std::io::Result<()>,
) -> Result<ExitStatus, AppError> {
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if cancel.load(Ordering::Acquire) {
            // An exit can race the signal. Only a confirmed termination counts
            // as cancellation. Keep the output reserved until the child exits.
            let sent = terminate(child);
            if let Err(err) = &sent {
                let _ = tx.send(JobEvent::Log(format!(
                    "无法终止转换进程，等待实际结果：{err}"
                )));
            }
            let status = child.wait()?;
            if sent.is_ok() && status.signal() == Some(Signal::KILL.as_raw()) {
                return Err(AppError::Cancelled);
            }
            return Ok(status);
        }
        thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io, process::Command, sync::mpsc};

    #[test]
    fn late_cancel_preserves_success_and_failure() {
        for code in [0, 2] {
            let mut child = Command::new("sh")
                .args(["-c", &format!("exit {code}")])
                .spawn()
                .unwrap();
            child.wait().unwrap();
            let status = wait_for_child(
                &mut child,
                &AtomicBool::new(true),
                &mpsc::channel().0,
                |_| panic!("already finished"),
            )
            .unwrap();
            assert_eq!(status.code(), Some(code));
        }
        assert!(matches!(
            classify_ocr_failure("cannot read cancel.pdf"),
            AppError::OcrFailed(_)
        ));
    }

    #[test]
    fn cancel_running_group_requires_confirmed_termination() {
        let mut child = Command::new("sleep")
            .arg("10")
            .process_group(0)
            .spawn()
            .unwrap();
        let result = wait_for_child(
            &mut child,
            &AtomicBool::new(true),
            &mpsc::channel().0,
            |child| kill_process_group(Pid::from_child(child), Signal::KILL).map_err(Into::into),
        );
        assert!(matches!(result, Err(AppError::Cancelled)));
        assert!(child.try_wait().unwrap().is_some());
    }

    #[test]
    fn unsuccessful_signal_waits_for_actual_result() {
        // Block on stdin so that the process cannot exit before try_wait.
        let mut child = Command::new("cat").stdin(Stdio::piped()).spawn().unwrap();
        let input = child.stdin.take();
        let (tx, rx) = mpsc::channel();
        let status = wait_for_child(&mut child, &AtomicBool::new(true), &tx, |_| {
            drop(input);
            Err(io::ErrorKind::PermissionDenied.into())
        })
        .unwrap();
        assert!(status.success());
        assert!(matches!(rx.try_recv(), Ok(JobEvent::Log(_))));
    }
}
