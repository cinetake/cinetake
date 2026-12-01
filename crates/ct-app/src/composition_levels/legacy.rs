//! Compatibility helpers for the former single Composition signal callers.
use super::*;
use ct_engine::audio_levels::scopes::ScopedRequest;
use ct_model::{ClipSource, Timeline};

impl CompositionLevels {
    pub fn status_at(&mut self, ctx: &egui::Context, at: Time, playing: bool) -> Status {
        if !self.active {
            return Status::Inactive;
        }
        let demand = (at, if playing { 50 } else { 0 });
        self.frame_request = Some(
            self.frame_request
                .map_or(demand, |old| (old.0.max(demand.0), old.1.max(demand.1))),
        );
        if let Some(status) = self.unavailable() {
            self.remember(&status);
            return pending_repaint(ctx, status);
        }
        let Some(owner) = self.manifest.clone() else {
            return Status::Unavailable(ScopeError::SourceUnavailable);
        };
        let Some((path, clip)) = composition_address(&owner.project().timeline, &mut Vec::new())
        else {
            return Status::Unavailable(ScopeError::SourceUnavailable);
        };
        let status = match owner.request(&path, clip, at) {
            Ok(ScopedRequest::Source(source)) => {
                self.observe_source(&path, clip, at, &source, playing)
            }
            Ok(ScopedRequest::Unbound) => Status::Unavailable(ScopeError::SourceUnavailable),
            Err(error) => Status::Unavailable(error),
        };
        // Historical callers demand immediately; include all requests already
        // collected by other views instead of replacing them with this one.
        self.end_frame();
        self.last_request = self.frame_request;
        if !self.frame_results.iter().any(|(time, _)| *time == at) {
            self.frame_results.push((at, status.clone()));
        }
        self.remember(&status);
        pending_repaint(ctx, status)
    }

    pub fn candidate_status(&mut self, ctx: &egui::Context, stamp: Stamp, at: Time) -> Status {
        self.candidate_status_with_mode(ctx, stamp, at, PayloadMode::Peaks)
    }

    pub fn candidate_status_with_waveform(
        &mut self,
        ctx: &egui::Context,
        stamp: Stamp,
        at: Time,
        needs_waveform: bool,
    ) -> Status {
        self.candidate_status_with_mode(
            ctx,
            stamp,
            at,
            if needs_waveform {
                PayloadMode::Waveform
            } else {
                PayloadMode::Peaks
            },
        )
    }

    pub fn candidate_status_with_mode(
        &mut self,
        ctx: &egui::Context,
        stamp: Stamp,
        at: Time,
        required: PayloadMode,
    ) -> Status {
        let mode = self
            .manifest
            .as_ref()
            .and_then(|owner| {
                owner
                    .sources()
                    .iter()
                    .find(|source| source.key == SourceKey::Composition)
            })
            .map(|source| source.config.mode);
        let declared = match required {
            PayloadMode::Peaks => true,
            PayloadMode::Waveform => self.config.mode.supports_waveform(),
            PayloadMode::Spectrum => self.config.mode == PayloadMode::Spectrum,
        };
        let supported = declared
            && mode.is_some_and(|mode| match required {
                PayloadMode::Peaks => true,
                PayloadMode::Waveform => mode.supports_waveform(),
                PayloadMode::Spectrum => mode == PayloadMode::Spectrum,
            });
        if self.stamp() != stamp || !self.active || !supported {
            return Status::Stale;
        }
        self.status_at(ctx, at, false)
    }
}

fn composition_address(
    timeline: &Timeline,
    path: &mut Vec<ClipId>,
) -> Option<(Vec<ClipId>, ClipId)> {
    for clip in timeline.tracks.iter().flat_map(|track| &track.clips) {
        match &clip.source {
            ClipSource::Annotation(annotation)
                if annotation.is_audio_visualizer() && annotation.audio_source.is_composition() =>
            {
                return Some((path.clone(), clip.id));
            }
            ClipSource::Group(group) => {
                path.push(clip.id);
                if let Some(address) = composition_address(&group.timeline, path) {
                    return Some(address);
                }
                path.pop();
            }
            _ => {}
        }
    }
    None
}
