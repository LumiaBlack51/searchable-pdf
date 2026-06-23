use std::{
    io::{BufRead, BufReader, Read},
    path::PathBuf,
    process::{Child, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Duration,
};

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

#[derive(Debug, Clone)]
pub struct JobController {
    cancel: Arc<AtomicBool>,
}

impl JobController {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }
}

pub fn start_job(job: OcrJob, deps: DependencyReport) -> (JobController, Receiver<JobEvent>) {
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let controller = JobController {
        cancel: Arc::clone(&cancel),
    };

    thread::spawn(move || run_job(job, deps, cancel, tx));

    (controller, rx)
}

fn run_job(job: OcrJob, deps: DependencyReport, cancel: Arc<AtomicBool>, tx: Sender<JobEvent>) {
    if !deps.ocrmypdf_found {
        let _ = tx.send(JobEvent::Failed(AppError::MissingOcrmypdf));
        return;
    }
    if !deps.tesseract_found {
        let _ = tx.send(JobEvent::Failed(AppError::MissingTesseract));
        return;
    }
    if !deps.has_language_expr(&job.language) {
        let missing = deps.missing_language_expr(&job.language).join("+");
        let _ = tx.send(JobEvent::Failed(AppError::MissingLanguagePack(missing)));
        return;
    }
    if let Err(err) = crate::error::validate_input_output(&job.input, &job.output) {
        let _ = tx.send(JobEvent::Failed(err));
        return;
    }

    let prepared = build_ocr_command(&job.input, &job.output, &job.options);
    let _ = tx.send(JobEvent::Started {
        command_line: prepared.display(),
    });

    let mut command = prepared.to_command();
    command.stdout(Stdio::piped()).stderr(Stdio::piped());

    let Ok(mut child) = command.spawn() else {
        let _ = tx.send(JobEvent::Failed(AppError::MissingOcrmypdf));
        return;
    };

    let process_log = Arc::new(Mutex::new(String::new()));
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    if let Some(stdout) = stdout {
        pipe_logs(stdout, tx.clone(), Arc::clone(&process_log));
    }
    if let Some(stderr) = stderr {
        pipe_logs(stderr, tx.clone(), Arc::clone(&process_log));
    }

    wait_for_child(&mut child, cancel, tx, process_log);
}

fn pipe_logs(
    stream: impl Read + Send + 'static,
    tx: Sender<JobEvent>,
    process_log: Arc<Mutex<String>>,
) {
    thread::spawn(move || {
        let reader = BufReader::new(stream);
        for line in reader.lines().map_while(Result::ok) {
            if let Ok(mut log) = process_log.lock() {
                log.push_str(&line);
                log.push('\n');
            }
            let _ = tx.send(JobEvent::Log(line.clone()));
            let parsed = parse_progress_line(&line);
            if parsed != ParsedProgress::Indeterminate {
                let _ = tx.send(JobEvent::Progress(parsed));
            }
        }
    });
}

fn wait_for_child(
    child: &mut Child,
    cancel: Arc<AtomicBool>,
    tx: Sender<JobEvent>,
    process_log: Arc<Mutex<String>>,
) {
    loop {
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = tx.send(JobEvent::Cancelled);
            return;
        }

        match child.try_wait() {
            Ok(Some(status)) if status.success() => {
                let _ = tx.send(JobEvent::Finished);
                return;
            }
            Ok(Some(_)) => {
                thread::sleep(Duration::from_millis(100));
                let log = process_log
                    .lock()
                    .map(|log| log.clone())
                    .unwrap_or_else(|_| "ocrmypdf exited with a non-zero status".to_string());
                let detail = if log.trim().is_empty() {
                    "ocrmypdf exited with a non-zero status".to_string()
                } else {
                    log
                };
                let _ = tx.send(JobEvent::Failed(classify_ocr_failure(&detail)));
                return;
            }
            Ok(None) => thread::sleep(Duration::from_millis(200)),
            Err(err) => {
                let _ = tx.send(JobEvent::Failed(AppError::Io(err.to_string())));
                return;
            }
        }
    }
}
