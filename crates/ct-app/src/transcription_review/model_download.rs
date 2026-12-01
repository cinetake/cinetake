//! Explicit optional setup. Opening the review creates no network or disk work.
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use super::{Repaint, backend};
use crate::EditorApp;

#[cfg(windows)]
mod http;
mod panel;
#[cfg(windows)]
mod transfer;
pub(super) use panel::show;

const DIRECTORY: &str = "caption-models-small-q8";
const MODEL_NAME: &str = "ggml-small-q8_0.bin";
const VAD_NAME: &str = "ggml-silero-v6.2.0.bin";
const MODEL_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small-q8_0.bin?download=true";
const VAD_URL: &str = "https://huggingface.co/ggml-org/whisper-vad/resolve/9ffd54a1e1ee413ddf265af9913beaf518d1639b/ggml-silero-v6.2.0.bin?download=true";

#[derive(Clone)]
struct Pin {
    name: &'static str,
    url: String,
    bytes: u64,
    sha: String,
}

#[derive(Clone)]
struct Plan {
    pins: [Pin; 2],
    #[cfg(all(test, windows))]
    loopback: bool,
}

impl Default for Plan {
    fn default() -> Self {
        Self {
            pins: [
                Pin {
                    name: MODEL_NAME,
                    url: MODEL_URL.into(),
                    bytes: backend::MODEL_BYTES,
                    sha: backend::MODEL_SHA.into(),
                },
                Pin {
                    name: VAD_NAME,
                    url: VAD_URL.into(),
                    bytes: backend::VAD_BYTES,
                    sha: backend::VAD_SHA.into(),
                },
            ],
            #[cfg(all(test, windows))]
            loopback: false,
        }
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
enum Status {
    #[default]
    Idle,
    Downloading,
    Cancelling,
    Cancelled,
    Saved,
    Selected,
    Failed,
}

#[derive(Debug)]
struct Pair {
    model: PathBuf,
    vad: PathBuf,
}

#[derive(Debug)]
enum Failure {
    Cancelled,
    Other(String),
}

impl From<std::io::Error> for Failure {
    fn from(error: std::io::Error) -> Self {
        Self::Other(error.to_string().chars().take(512).collect())
    }
}

struct Job {
    cancel: Arc<AtomicBool>,
    owner: Arc<()>,
    handle: JoinHandle<Result<Pair, Failure>>,
}

#[derive(Default)]
pub(super) struct Setup {
    shown: bool,
    parent: Option<PathBuf>,
    plan: Plan,
    job: Option<Job>,
    progress: Arc<AtomicU64>,
    status: Status,
    error: Option<String>,
    saved: Option<PathBuf>,
    #[cfg(test)]
    picker: Option<Box<dyn FnMut() -> Option<PathBuf> + Send>>,
}

impl Setup {
    fn busy(&self) -> bool {
        self.job.is_some()
    }

    fn start(&mut self, profile: backend::ModelProfile, owner: Arc<()>, repaint: Repaint) -> bool {
        if profile != backend::ModelProfile::SmallQ8 || self.busy() {
            return false;
        }
        let Some(parent) = self.parent.clone() else {
            return false;
        };
        let plan = self.plan.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let signal = Arc::clone(&cancel);
        let progress = Arc::clone(&self.progress);
        progress.store(0, Ordering::Relaxed);
        self.error = None;
        self.saved = None;
        match thread::Builder::new()
            .name("ct-caption-model-download".into())
            .spawn(move || {
                #[cfg(windows)]
                let result = transfer::download(&parent, &plan, &signal, &progress, &repaint);
                #[cfg(not(windows))]
                let result = {
                    let _ = (parent, plan, signal, progress);
                    Err(Failure::Other("cap-model-download-windows".into()))
                };
                repaint();
                result
            }) {
            Ok(handle) => {
                self.job = Some(Job {
                    cancel,
                    owner,
                    handle,
                });
                self.status = Status::Downloading;
            }
            Err(error) => {
                self.error = Some(error.to_string());
                self.status = Status::Failed;
            }
        }
        true
    }

    pub(super) fn cancel(&mut self) {
        if let Some(job) = &self.job {
            job.cancel.store(true, Ordering::Release);
            self.status = Status::Cancelling;
        }
    }

    fn poll(&mut self) -> Option<(Arc<()>, bool, Pair)> {
        if !self
            .job
            .as_ref()
            .is_some_and(|job| job.handle.is_finished())
        {
            return None;
        }
        let job = self.job.take().expect("finished setup worker");
        let cancelled = job.cancel.load(Ordering::Acquire);
        let result = job
            .handle
            .join()
            .unwrap_or_else(|_| Err(Failure::Other("cap-model-download-failed".into())));
        match result {
            Ok(pair) => {
                // Publication is permanent even if Close/Cancel won the UI race.
                self.saved = pair.model.parent().map(PathBuf::from);
                self.status = Status::Saved;
                Some((job.owner, !cancelled, pair))
            }
            Err(Failure::Cancelled) => {
                self.status = Status::Cancelled;
                None
            }
            Err(Failure::Other(error)) => {
                if cancelled {
                    self.status = Status::Cancelled;
                } else {
                    self.status = Status::Failed;
                    self.error = Some(error);
                }
                None
            }
        }
    }
}

impl Drop for Setup {
    fn drop(&mut self) {
        self.cancel();
        // Detach; the sole worker still owns native handles and staging cleanup.
    }
}

pub(super) fn update(app: &mut EditorApp, ctx: &egui::Context) {
    let review = &mut app.transcription_review;
    if !review.open {
        review.download.cancel();
    }
    let completed = review.download.poll();
    if review.download.busy() {
        ctx.request_repaint_after(Duration::from_millis(100));
    }
    if let Some((owner, adopt, pair)) = completed
        && adopt
        && review.open
        && review.profile() == backend::ModelProfile::SmallQ8
        && Arc::ptr_eq(&owner, &review.model_owner)
        && super::configure(app, pair.model, pair.vad)
    {
        app.transcription_review.download.status = Status::Selected;
    }
}

#[cfg(all(test, windows))]
mod tests;

#[cfg(test)]
mod profile_tests;
