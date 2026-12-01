//! Typed startup custody, including retained input when a worker cannot be spawned.

use std::sync::{Arc, Mutex, mpsc};

use ct_capture::{Recorder, RecorderError, RecordingSettings, recovery::Registry, webcam::Webcam};

use super::super::window_start::Starter;
use crate::automation::recording::Folder;

mod ready_slot;
use ready_slot::{Offer, Outcome, Owner, Rejection};

pub(super) struct Input {
    pub settings: RecordingSettings,
    pub camera: Option<Webcam>,
    pub registry: Option<Registry>,
}

impl Drop for Input {
    fn drop(&mut self) {
        // Only unstarted input can reach the UI's last-owner Drop after spawn
        // failure. The existing camera thread retains and releases its source.
        // Normal worker cleanup takes the camera first and uses ordinary Drop.
        if let Some(camera) = self.camera.take() {
            camera.stop_without_waiting();
        }
    }
}

pub(super) enum Completion {
    Failed(RecorderError),
    Cancelled(std::io::Result<()>),
    Preserved,
    Adopted,
    WorkerFailed,
}

pub(super) enum Poll {
    Ready(Box<Recorder>),
    Finished(Completion),
}

struct Work {
    input: Input,
    starter: Starter,
    owner: Owner<Box<Recorder>>,
    folder: Option<Arc<Folder>>,
}

impl Work {
    fn run(self, ctx: &egui::Context) -> Completion {
        let Self {
            mut input,
            starter,
            mut owner,
            folder: _folder,
        } = self;
        if owner.rejection().is_some() {
            // Cancellation before launch never opens a source or a recovery lease.
            drop(input.camera.take());
            return Completion::Cancelled(Ok(()));
        }
        let result = starter(
            input.settings.clone(),
            input.camera.take(),
            input.registry.take(),
        );
        let recorder = match result {
            Ok(recorder) => recorder,
            Err(error) => return Completion::Failed(error),
        };
        owner.publish(recorder);
        ctx.request_repaint();
        match owner.wait() {
            Outcome::Accepted => Completion::Adopted,
            Outcome::Rejected {
                value,
                reason: Rejection::Cancelled,
            } => {
                value.freeze_stop_boundary();
                Completion::Cancelled(value.discard())
            }
            Outcome::Rejected {
                value,
                reason: Rejection::Preserve,
            } => {
                // Keep the managed descriptor and media available for recovery.
                // Drop drains native work on its owning thread.
                drop(value);
                Completion::Preserved
            }
            Outcome::Rejected {
                value,
                reason: Rejection::OwnerLost,
            } => {
                // Unexpected owner loss preserves recoverable files. Native Drop
                // and publication/encoder cleanup cannot run on the UI thread.
                drop(value);
                Completion::Cancelled(Ok(()))
            }
        }
    }
}

pub(super) struct Job {
    work: Arc<Mutex<Option<Work>>>,
    offer: Offer<Box<Recorder>>,
    receiver: Option<mpsc::Receiver<Completion>>,
    pub spawn_error: Option<String>,
    pub cancelling: bool,
    completed: bool,
}

impl Job {
    pub fn new(input: Input, starter: Starter) -> Self {
        let (offer, owner) = ready_slot::channel();
        Self {
            work: Arc::new(Mutex::new(Some(Work {
                input,
                starter,
                owner,
                folder: None,
            }))),
            offer,
            receiver: None,
            spawn_error: None,
            cancelling: false,
            completed: false,
        }
    }

    pub fn start(&mut self, ctx: &egui::Context) {
        self.start_using(ctx, |work| {
            std::thread::Builder::new()
                .name("recording-startup".into())
                .spawn(work)
        });
    }

    fn start_using(
        &mut self,
        ctx: &egui::Context,
        spawn: impl FnOnce(Box<dyn FnOnce() + Send>) -> std::io::Result<std::thread::JoinHandle<()>>,
    ) {
        if self.receiver.is_some() || self.completed {
            return;
        }
        let work = self.work.clone();
        let ctx = ctx.clone();
        let (send, receive) = mpsc::channel();
        let launched = spawn(Box::new(move || {
            ct_capture::win::ensure_mta();
            let work = work.lock().unwrap_or_else(|e| e.into_inner()).take();
            if let Some(work) = work {
                // Owner's unwind guard drains a published value before this
                // terminal notification, even if the worker panics after Ready.
                let result =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work.run(&ctx)))
                        .unwrap_or(Completion::WorkerFailed);
                let _ = send.send(result);
                ctx.request_repaint();
            }
        }));
        match launched {
            Ok(_) => {
                self.receiver = Some(receive);
                self.spawn_error = None;
            }
            Err(error) => self.spawn_error = Some(error.to_string()),
        }
    }

    pub fn cancel(&mut self) {
        self.cancelling = true;
        self.offer.cancel();
    }

    pub fn preserve(&mut self) {
        self.cancelling = true;
        self.offer.preserve();
    }

    pub fn keep_folder(&mut self, folder: Arc<Folder>) {
        if let Some(work) = self.work.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            work.folder = Some(folder);
        }
    }

    /// The caller processes UI and hotkey cancellation before attempting adoption.
    pub fn poll(&mut self) -> Option<Poll> {
        if self.completed {
            return None;
        }
        if let Some(recorder) = self.offer.take() {
            self.completed = true;
            return Some(Poll::Ready(recorder));
        }
        let receiver = self.receiver.as_ref()?;
        let completion = match receiver.try_recv() {
            Ok(completion) => completion,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => Completion::WorkerFailed,
        };
        self.completed = true;
        self.receiver = None;
        Some(Poll::Finished(completion))
    }
}

#[cfg(test)]
mod tests;
