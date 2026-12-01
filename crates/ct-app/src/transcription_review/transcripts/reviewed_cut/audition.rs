//! Explicit Before/After root-mix audition; no device discovery or document edits.
//!
//! The controller supplies immutable projects, a verified source pin and current
//! authority on every poll. E20 owns the bounded render and output implementation.

use crate::alignment_review::audition as mix;
use crate::transcription_review::transcripts::verification;
use ct_audio::{AudioOutput, AudioSink};
use ct_model::{Project, Time};
use egui::Context;
use std::ops::Range;
use std::sync::{
    Arc,
    mpsc::{SyncSender, sync_channel},
};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Version {
    Before,
    After,
}
impl Version {
    fn mode(self) -> mix::Mode {
        match self {
            Self::Before => mix::Mode::Original,
            Self::After => mix::Mode::Aligned,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Phase {
    #[default]
    Idle,
    Rendering,
    Playing,
    Cancelling,
    Stopped,
    Finished,
    Failed,
}

/// Keep both snapshots and the original file pin through join and playback.
struct Capture {
    original: Arc<Project>,
    after: Arc<Project>,
    _pin: Arc<verification::SourcePin>,
}

struct Pending {
    job: Option<mix::RenderJob>,
    capture: Option<Capture>,
    cancelled: bool,
    version: Version,
    retirement: SyncSender<(mix::RenderJob, Capture)>,
}
impl Pending {
    fn spawn(
        capture: Capture,
        window: Range<Time>,
        rate: u32,
        version: Version,
        ctx: &Context,
    ) -> Result<Self, ()> {
        // Establish the final-drop owner before native work can exist. Ordinary
        // Stop retains Pending on the UI and joins through try_finish instead.
        let (retirement, receiver) = sync_channel::<(mix::RenderJob, Capture)>(1);
        let _retirement = std::thread::Builder::new()
            .name("reviewed-cut-audition-retire".into())
            .spawn(move || {
                if let Ok((job, capture)) = receiver.recv() {
                    drop(job); // E20 cancels and joins here, off the UI thread.
                    drop(capture);
                }
            })
            .map_err(|_| ())?;
        let request = mix::RenderRequest {
            original: Arc::clone(&capture.original),
            aligned: Arc::clone(&capture.after),
            window,
            rate,
        };
        let ctx = ctx.clone();
        let job = mix::RenderJob::spawn(request, Arc::new(move || ctx.request_repaint()))
            .map_err(|_| ())?;
        Ok(Self {
            job: Some(job),
            capture: Some(capture),
            cancelled: false,
            version,
            retirement,
        })
    }

    fn cancel(&mut self) {
        self.cancelled = true;
        if let Some(job) = &self.job {
            job.cancel();
        }
    }

    fn is_finished(&self) -> bool {
        self.job.as_ref().is_none_or(mix::RenderJob::is_finished)
    }

    fn finish(&mut self) -> Option<Result<(mix::PreparedPair, Capture), mix::Error>> {
        let result = self.job.as_mut()?.try_finish()?;
        self.job = None;
        Some(result.and_then(|pair| {
            self.capture
                .take()
                .map(|capture| (pair, capture))
                .ok_or(mix::Error::WorkerFailed)
        }))
    }
}
impl Drop for Pending {
    fn drop(&mut self) {
        self.cancel();
        if let Some(job) = self.job.take() {
            // Sole send into capacity one; receiver is already alive and does
            // no fallible work before recv. Its custody includes the file pin.
            let capture = self.capture.take().unwrap();
            let _ = self.retirement.send((job, capture));
        }
    }
}

#[derive(Default)]
pub(crate) struct Session {
    pending: Option<Pending>,
    active: Option<Capture>,
    output: Option<mix::Output>,
    phase: Phase,
}
impl Session {
    /// Consume only the explicitly supplied output. A busy session refuses a
    /// replacement, including when cancelled native work has not yet joined.
    #[allow(clippy::too_many_arguments)] // Controller-facing ownership transfer.
    pub(crate) fn start(
        &mut self,
        original: Arc<Project>,
        after: Arc<Project>,
        window: Range<Time>,
        pin: Arc<verification::SourcePin>,
        output: AudioOutput,
        mut sink: AudioSink,
        version: Version,
        ctx: &Context,
    ) -> Result<(), ()> {
        output.set_paused(true);
        sink.clear();
        if self.busy() {
            return Err(());
        }
        let result = mix::Output::from_parts(output, sink)
            .map_err(|_| ())
            .and_then(|output| {
                let capture = Capture {
                    original,
                    after,
                    _pin: pin,
                };
                Pending::spawn(capture, window, output.sample_rate(), version, ctx)
                    .map(|pending| (output, pending))
            });
        match result {
            Ok((output, pending)) => {
                self.output = Some(output);
                self.pending = Some(pending);
                self.phase = Phase::Rendering;
                ctx.request_repaint();
                Ok(())
            }
            Err(()) => {
                self.phase = Phase::Failed;
                Err(())
            }
        }
    }

    /// Freshness is supplied by the owning controller, including all mix inputs.
    /// Revocation happens before joining or publishing a completed render, and
    /// cannot be reversed by a later fresh=true poll of the same request.
    pub(crate) fn poll(&mut self, fresh: bool, ctx: &Context) {
        if !fresh && self.busy() {
            self.stop();
        }
        if self.pending.as_ref().is_some_and(Pending::is_finished)
            && let Some(result) = self.pending.as_mut().unwrap().finish()
        {
            let pending = self.pending.take().unwrap();
            match result {
                Ok((pair, capture)) if fresh && !pending.cancelled => {
                    let started = self.output.as_mut().is_some_and(|output| {
                        output.start(Arc::new(pair), pending.version.mode()).is_ok()
                    });
                    if started {
                        self.active = Some(capture);
                        self.phase = Phase::Playing;
                    } else {
                        self.clear_output();
                        self.phase = Phase::Failed;
                    }
                }
                _ => {
                    self.clear_output();
                    self.phase = if pending.cancelled || !fresh {
                        Phase::Stopped
                    } else {
                        Phase::Failed
                    };
                }
            }
        }
        if self.pending.is_none() && self.output.as_mut().is_some_and(|output| !output.update()) {
            self.clear_output();
            self.phase = Phase::Finished;
        }
        if self.busy() {
            ctx.request_repaint_after(Duration::from_millis(20));
        }
    }

    fn clear_output(&mut self) {
        if let Some(mut output) = self.output.take() {
            output.stop();
        }
        drop(self.active.take());
    }

    pub(crate) fn stop(&mut self) {
        self.clear_output();
        self.phase = if let Some(pending) = &mut self.pending {
            pending.cancel();
            Phase::Cancelling
        } else {
            Phase::Stopped
        };
    }

    pub(crate) fn busy(&self) -> bool {
        self.pending.is_some() || self.output.is_some()
    }

    pub(crate) fn phase(&self) -> Phase {
        self.phase
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.stop();
        // Pending's pre-established receiver owns any still-unjoined job and
        // capture. No RenderJob is synchronously dropped on this UI path.
        self.pending = None;
    }
}

#[cfg(test)]
mod tests;
