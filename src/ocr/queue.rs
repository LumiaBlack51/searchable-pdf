use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

use super::job::JobEvent;
use crate::error::AppError;

type Work = Box<dyn FnOnce(&AtomicBool, &Sender<JobEvent>) -> Result<(), AppError> + Send>;

struct Task {
    output: PathBuf,
    cancel: Arc<AtomicBool>,
    tx: Sender<JobEvent>,
    run: Work,
}

#[derive(Default)]
struct State {
    active: Option<PathBuf>,
    waiting: VecDeque<Task>,
}

// A single FIFO worker shares the OCR process budget across batches and windows.
// OCRmyPDF still parallelizes pages according to the selected policy.
#[derive(Default, Clone)]
pub(super) struct JobQueue(Arc<Mutex<State>>);

pub struct JobController {
    queue: JobQueue,
    cancel: Arc<AtomicBool>,
}

impl JobController {
    pub fn cancel(&self) {
        let mut state = self.queue.0.lock().unwrap();
        self.cancel.store(true, Ordering::Release);
        if let Some(index) = state
            .waiting
            .iter()
            .position(|task| Arc::ptr_eq(&task.cancel, &self.cancel))
        {
            let task = state.waiting.remove(index).unwrap();
            let _ = task.tx.send(JobEvent::Cancelled);
        }
    }
}

impl JobQueue {
    pub fn submit(
        &self,
        output: PathBuf,
        run: impl FnOnce(&AtomicBool, &Sender<JobEvent>) -> Result<(), AppError> + Send + 'static,
    ) -> Result<(JobController, Receiver<JobEvent>), AppError> {
        let mut state = self.0.lock().unwrap();
        if state.active.as_ref() == Some(&output)
            || state.waiting.iter().any(|task| task.output == output)
        {
            return Err(AppError::OutputInUse);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let task = Task {
            output,
            cancel: cancel.clone(),
            tx,
            run: Box::new(run),
        };
        if state.active.is_some() {
            state.waiting.push_back(task);
        } else {
            state.active = Some(task.output.clone());
            let queue = self.clone();
            thread::spawn(move || queue.drain(task));
        }
        Ok((
            JobController {
                queue: self.clone(),
                cancel,
            },
            rx,
        ))
    }

    fn drain(&self, mut task: Task) {
        loop {
            let event = match (task.run)(&task.cancel, &task.tx) {
                Ok(()) => JobEvent::Finished,
                Err(AppError::Cancelled) => JobEvent::Cancelled,
                Err(err) => JobEvent::Failed(err),
            };
            let mut state = self.0.lock().unwrap();
            state.active = None;
            let _ = task.tx.send(event);
            let Some(next) = state.waiting.pop_front() else {
                return;
            };
            state.active = Some(next.output.clone());
            task = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const TIMEOUT: Duration = Duration::from_secs(5);

    fn terminal(events: Receiver<JobEvent>) -> JobEvent {
        let event = events.recv_timeout(TIMEOUT).unwrap();
        assert!(matches!(
            events.recv_timeout(TIMEOUT),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ));
        event
    }

    #[test]
    fn batches_share_one_fifo_worker() {
        for size in [1, 16, 64] {
            let queue = JobQueue::default();
            let (started, order) = mpsc::channel();
            let busy = Arc::new(AtomicBool::new(false));
            let mut jobs = Vec::new();
            for id in 0..size {
                let started = started.clone();
                let busy = busy.clone();
                let (release, gate) = mpsc::channel();
                let (_, events) = queue
                    .submit(format!("{id}.pdf").into(), move |_, _| {
                        assert!(!busy.swap(true, Ordering::SeqCst));
                        started.send(id).unwrap();
                        gate.recv_timeout(TIMEOUT).unwrap();
                        busy.store(false, Ordering::SeqCst);
                        Ok(())
                    })
                    .unwrap();
                jobs.push((release, events));
            }
            for (id, (release, events)) in jobs.into_iter().enumerate() {
                assert_eq!(order.recv_timeout(TIMEOUT).unwrap(), id);
                release.send(()).unwrap();
                assert!(matches!(terminal(events), JobEvent::Finished));
            }
        }
    }

    #[test]
    fn reservations_last_until_failure_or_waiting_cancellation() {
        let queue = JobQueue::default();
        let (release, gate) = mpsc::channel();
        let (_, failed) = queue
            .submit("active.pdf".into(), move |_, _| {
                gate.recv_timeout(TIMEOUT).unwrap();
                Err(AppError::InvalidOutput)
            })
            .unwrap();
        let (pending, cancelled) = queue
            .submit("waiting.pdf".into(), |_, _| panic!("cancelled job ran"))
            .unwrap();
        let submit = |name: &str| queue.submit(name.into(), |_, _| Ok(()));
        assert!(matches!(submit("active.pdf"), Err(AppError::OutputInUse)));
        assert!(matches!(submit("waiting.pdf"), Err(AppError::OutputInUse)));
        pending.cancel();
        assert!(matches!(terminal(cancelled), JobEvent::Cancelled));
        let (_, retry) = submit("waiting.pdf").unwrap();
        release.send(()).unwrap();
        assert!(matches!(
            terminal(failed),
            JobEvent::Failed(AppError::InvalidOutput)
        ));
        let (_, next) = submit("active.pdf").unwrap();
        for events in [retry, next] {
            assert!(matches!(terminal(events), JobEvent::Finished));
        }
    }
}
