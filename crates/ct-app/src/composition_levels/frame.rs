//! Frame-local observations and bounded owned addresses for the shared actor.
use std::cell::RefCell;

use super::*;
use ct_engine::audio_levels::scopes::{ResolvedSource, ScopedRequest};
use ct_engine::audio_levels::{AudioFrame, VisualRequest, VisualSignals};

pub(super) struct OwnedDemand {
    path: Vec<ClipId>,
    clip: ClipId,
    outer: Time,
    count: u64,
    prefetch: usize,
}

impl CompositionLevels {
    /// Paint current visual state using only nonblocking observations. Every
    /// scene callback adds demand; end_frame submits the complete UI pass once.
    pub fn draw<R>(
        &mut self,
        ctx: &egui::Context,
        project: &Project,
        stamp: Option<Stamp>,
        playing: bool,
        paint: impl FnOnce(Option<&AudioFrame<'_>>) -> R,
    ) -> (R, Status) {
        if !project.uses_audio_levels() {
            return (paint(None), Status::Inactive);
        }
        let blocked = if stamp.is_some_and(|stamp| stamp != self.stamp() || !self.active) {
            Some(Status::Stale)
        } else if !self.active {
            Some(Status::Inactive)
        } else {
            self.unavailable()
        };
        if let Some(status) = blocked {
            self.remember(&status);
            return (paint(None), pending_repaint(ctx, status));
        }
        let Some(owner) = self.manifest.clone() else {
            return (
                paint(None),
                Status::Unavailable(ScopeError::SourceUnavailable),
            );
        };
        let manager = RefCell::new(&mut *self);
        let summary = RefCell::new(Status::Inactive);
        let (result, valid) = {
            let lookup = |request: VisualRequest<'_>| -> Option<VisualSignals> {
                let status = manager.borrow_mut().observe(request, playing);
                status::merge(&mut summary.borrow_mut(), &status);
                status.signals()
            };
            let frame = AudioFrame::new(&owner, project, &lookup);
            let valid = frame.is_some();
            (paint(frame.as_ref()), valid)
        };
        let status = if valid {
            summary.into_inner()
        } else {
            Status::Stale
        };
        let manager = manager.into_inner();
        manager.remember(&status);
        if manager.waiting {
            // A failed source may own the notice while a ready-but-contended
            // sibling still needs a paused retry without another publication.
            ctx.request_repaint_after(Duration::from_millis(40));
        }
        (result, pending_repaint(ctx, status))
    }

    fn observe(&mut self, request: VisualRequest<'_>, playing: bool) -> Status {
        let source = match request.source {
            Ok(source) => source,
            Err(error) => return Status::Unavailable(error),
        };
        self.observe_source(request.path, request.clip, request.outer, &source, playing)
    }

    pub(super) fn observe_source(
        &mut self,
        path: &[ClipId],
        clip: ClipId,
        outer: Time,
        source: &ResolvedSource<'_>,
        playing: bool,
    ) -> Status {
        let key = source.source().key.clone();
        let count = source.completed_buckets();
        let prefetch = if playing { 50 } else { 0 };
        self.demands
            .entry(key.clone())
            .and_modify(|previous| {
                previous.prefetch = previous.prefetch.max(prefetch);
                if count > previous.count {
                    previous.path = path.to_vec();
                    previous.clip = clip;
                    previous.outer = outer;
                    previous.count = count;
                }
            })
            .or_insert_with(|| OwnedDemand {
                path: path.to_vec(),
                clip,
                outer,
                count,
                prefetch,
            });
        let status = self
            .observations
            .entry((key, count))
            .or_insert_with(|| waveform::lookup(self.worker.as_ref(), source))
            .clone();
        self.remember(&status);
        status
    }

    /// A no-composition pass submits an empty batch, clearing obsolete targets.
    /// All addresses are resolved again against the same accepted immutable owner.
    pub fn end_frame(&mut self) {
        let signature: Vec<_> = self
            .demands
            .iter()
            .map(|(key, demand)| (key.clone(), demand.count, demand.prefetch))
            .collect();
        if self.submitted.as_ref() == Some(&signature) {
            return;
        }
        let Some(owner) = self.manifest.as_ref() else {
            return;
        };
        let Some(worker) = self.worker.as_ref() else {
            return;
        };
        let requests = self
            .demands
            .values()
            .map(
                |address| match owner.request(&address.path, address.clip, address.outer)? {
                    ScopedRequest::Source(source) => Ok(source),
                    ScopedRequest::Unbound => Err(ScopeError::SourceUnavailable),
                },
            )
            .collect::<Result<Vec<_>, ScopeError>>();
        let result = match requests {
            Ok(requests) => {
                let prefetch = self
                    .demands
                    .values()
                    .map(|request| request.prefetch)
                    .max()
                    .unwrap_or(0);
                worker
                    .request_frame(owner, &requests, prefetch)
                    .err()
                    .map(waveform::error)
            }
            Err(error) => Some(Status::Unavailable(error)),
        };
        if let Some(status) = result {
            self.remember(&status);
            if let Status::Failed(error) = status {
                self.startup_error = Some(error);
            }
        } else {
            // Stable paused views must not keep waking/contending with the actor.
            // Replacement and Retry clear this generation-local witness.
            self.submitted = Some(signature);
        }
    }
}
