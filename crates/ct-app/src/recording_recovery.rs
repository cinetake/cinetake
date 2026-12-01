//! Asynchronous recovery offers. The caller owns project import and acknowledgement;
//! this service never touches a default registry or the current document.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use crossbeam_channel::{Receiver, TryRecvError};
use ct_capture::recovery::{
    PublishedRecording, RecoveryCandidate, RecoveryState, RecoveryWarning, Registry,
};

#[cfg(test)]
mod tests;
mod ui;

pub struct State {
    registry: Registry,
    candidates: Vec<RecoveryCandidate>,
    error: Option<(WorkKind, String)>,
    open: bool,
    worker: Option<Worker>,
    settling: u8,
}

#[derive(Clone, Copy)]
enum WorkKind {
    Discover,
    Recover,
    Dismiss,
}

#[derive(Debug)]
enum Completed {
    Discovered(Vec<RecoveryCandidate>),
    Recovered {
        id: String,
        recording: PublishedRecording,
    },
    Dismissed {
        ids: Vec<String>,
        error: Option<String>,
    },
    OfferRetired(String),
}

struct Worker {
    receiver: Receiver<Result<Completed, String>>,
    cancel: Arc<AtomicBool>,
    kind: WorkKind,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

impl State {
    pub fn new(registry: Registry) -> Self {
        Self {
            registry,
            candidates: Vec::new(),
            error: None,
            open: false,
            worker: None,
            settling: 0,
        }
    }

    pub fn registry(&self) -> &Registry {
        &self.registry
    }
    pub fn is_busy(&self) -> bool {
        self.worker.is_some()
    }
    pub fn is_open(&self) -> bool {
        self.open
    }
    pub fn is_settling(&self) -> bool {
        self.settling > 0
    }

    /// Discovery is passive until results are available. Other modal workflows may
    /// finish first; show(allow_open=false) preserves the offer for a later frame.
    pub fn discover(&mut self, ctx: &egui::Context) {
        if self.is_busy() {
            return;
        }
        let registry = self.registry.clone();
        self.spawn(ctx, WorkKind::Discover, move |cancel| {
            if cancel.load(Ordering::Acquire) {
                return Err(String::new());
            }
            registry
                .discover()
                .map(Completed::Discovered)
                .map_err(|error| error.to_string())
        });
    }

    pub fn recover(&mut self, ctx: &egui::Context, id: &str) {
        if self.is_busy()
            || !self.candidates.iter().any(|candidate| {
                candidate.id == id && !matches!(candidate.state, RecoveryState::Unavailable(_))
            })
        {
            return;
        }
        let registry = self.registry.clone();
        let id = id.to_owned();
        self.open = true;
        self.spawn(ctx, WorkKind::Recover, move |cancel| {
            if cancel.load(Ordering::Acquire) {
                return Err(String::new());
            }
            let Some(session) = registry
                .claim_offered(&id)
                .map_err(|error| error.to_string())?
            else {
                return Ok(Completed::OfferRetired(id));
            };
            let recording = session.recover(cancel).map_err(|error| error.to_string())?;
            Ok(Completed::Recovered { id, recording })
        });
    }

    fn dismiss(&mut self, ctx: &egui::Context, ids: Vec<String>) {
        if self.is_busy() {
            return;
        }
        let candidates: Vec<_> = self
            .candidates
            .iter()
            .filter(|candidate| ids.contains(&candidate.id))
            .cloned()
            .collect();
        if candidates.is_empty() {
            return;
        }
        let registry = self.registry.clone();
        self.spawn(ctx, WorkKind::Dismiss, move |cancel| {
            let mut ids = Vec::new();
            let mut errors = Vec::new();
            for candidate in candidates {
                if cancel.load(Ordering::Acquire) {
                    break;
                }
                match registry.dismiss(&candidate.id) {
                    Ok(()) => ids.push(candidate.id),
                    Err(error) => errors.push(format!("{}: {error}", candidate.output.display())),
                }
            }
            Ok(Completed::Dismissed {
                ids,
                error: (!errors.is_empty()).then(|| errors.join("\n")),
            })
        });
    }

    /// A cancelled worker remains busy until it releases its lease/result. In
    /// particular, a late successful publication is never automatically imported.
    pub fn cancel(&mut self) {
        if let Some(worker) = &self.worker {
            worker.cancel.store(true, Ordering::Release);
        } else {
            self.later();
        }
    }

    pub fn later(&mut self) {
        if !self.is_busy() {
            self.open = false;
            self.error = None;
        }
    }

    pub fn poll(&mut self) -> Option<PublishedRecording> {
        self.settling = self.settling.saturating_sub(1);
        let worker = self.worker.as_ref()?;
        let result = match worker.receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(ct_i18n::tr("recording-recovery-worker-error")),
        };
        let cancelled = worker.cancel.load(Ordering::Acquire);
        let kind = worker.kind;
        self.worker = None;
        self.settling = 2;
        // Dismissals already persisted before cancellation must also leave the UI.
        if cancelled
            && !matches!(
                result,
                Ok(Completed::Dismissed { .. } | Completed::OfferRetired(_))
            )
        {
            if let Ok(Completed::Recovered { id, recording }) = &result
                && let Some(candidate) = self
                    .candidates
                    .iter_mut()
                    .find(|candidate| candidate.id == *id)
            {
                candidate.state = RecoveryState::PendingImport;
                candidate.output = recording.path.clone();
            }
            self.error = None;
            return None;
        }
        match result {
            Ok(Completed::Discovered(candidates)) => {
                self.open = !candidates.is_empty();
                self.candidates = candidates;
            }
            Ok(Completed::Recovered { id, recording }) => {
                self.candidates.retain(|candidate| candidate.id != id);
                self.open = !self.candidates.is_empty();
                return Some(recording);
            }
            Ok(Completed::Dismissed { ids, error }) => {
                self.candidates
                    .retain(|candidate| !ids.contains(&candidate.id));
                self.error = error.map(|error| (WorkKind::Dismiss, error));
                self.open = !self.candidates.is_empty() || self.error.is_some();
            }
            Ok(Completed::OfferRetired(id)) => {
                self.candidates.retain(|candidate| candidate.id != id);
                self.open = !self.candidates.is_empty();
            }
            Err(error) => {
                self.error = Some((kind, error));
                self.open = true;
            }
        }
        None
    }

    fn spawn(
        &mut self,
        ctx: &egui::Context,
        kind: WorkKind,
        work: impl FnOnce(&AtomicBool) -> Result<Completed, String> + Send + 'static,
    ) {
        let (sender, receiver) = crossbeam_channel::bounded(1);
        let cancel = Arc::new(AtomicBool::new(false));
        let (worker_cancel, ctx) = (cancel.clone(), ctx.clone());
        self.error = None;
        match std::thread::Builder::new()
            .name("recording-recovery".into())
            .spawn(move || {
                let result = work(&worker_cancel);
                let _ = sender.send(result);
                ctx.request_repaint();
            }) {
            Ok(_) => {
                self.worker = Some(Worker {
                    receiver,
                    cancel,
                    kind,
                })
            }
            Err(error) => {
                self.error = Some((kind, error.to_string()));
                self.open = true;
            }
        }
    }
}

pub fn warning_text(warning: RecoveryWarning) -> String {
    ct_i18n::tr(match warning {
        RecoveryWarning::SidecarTruncated => "recording-recovery-sidecar-truncated",
        RecoveryWarning::SidecarMissing => "recording-recovery-sidecar-missing",
        RecoveryWarning::SidecarInvalid => "recording-recovery-sidecar-invalid",
        RecoveryWarning::MediaInterrupted => "recording-recovery-media-interrupted",
    })
}
