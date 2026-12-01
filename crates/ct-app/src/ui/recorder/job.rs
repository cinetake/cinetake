//! One owned finalization operation. Dropping the receiver never joins native work.

use std::sync::{Arc, Mutex, mpsc};

use super::finishing::Completion;

pub(super) type Work = Box<dyn FnOnce() -> Completion + Send + 'static>;

pub(super) struct Job {
    work: Arc<Mutex<Option<Work>>>,
    receiver: Option<mpsc::Receiver<Completion>>,
    pub spawn_error: Option<String>,
    completed: bool,
}

impl Job {
    pub fn new(work: Work) -> Self {
        Self {
            work: Arc::new(Mutex::new(Some(work))),
            receiver: None,
            spawn_error: None,
            completed: false,
        }
    }

    pub fn start(&mut self, ctx: &egui::Context) {
        self.start_using(ctx, |work| {
            std::thread::Builder::new()
                .name("recording-finalizer".into())
                .spawn(work)
        });
    }

    pub(super) fn start_using(
        &mut self,
        ctx: &egui::Context,
        spawn: impl FnOnce(Box<dyn FnOnce() + Send>) -> std::io::Result<std::thread::JoinHandle<()>>,
    ) {
        if self.receiver.is_some() || self.completed {
            return;
        }
        let work = self.work.clone();
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        // On a spawn failure this Job still owns the unstarted work. In particular,
        // dropping a failed spawn closure cannot run Recorder::drop on the UI thread.
        let launched = spawn(Box::new(move || {
            ct_capture::win::ensure_mta();
            let work = work
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .take();
            if let Some(work) = work {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
                    .unwrap_or(Completion::WorkerFailed);
                let _ = sender.send(result);
                ctx.request_repaint();
            }
        }));
        match launched {
            Ok(_) => {
                self.receiver = Some(receiver);
                self.spawn_error = None;
            }
            Err(error) => self.spawn_error = Some(error.to_string()),
        }
    }

    pub fn poll(&mut self) -> Option<Completion> {
        let receiver = self.receiver.as_ref()?;
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => Completion::WorkerFailed,
        };
        self.receiver = None;
        self.completed = true;
        Some(result)
    }
}
