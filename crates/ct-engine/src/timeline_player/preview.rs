use super::*;
use crate::preview_sources::PreviewFailure;
use ct_model::MediaInfo;
use std::collections::VecDeque;
use std::path::Path;

#[derive(Default)]
pub(super) struct State {
    sources: PreviewSources,
    failed: Vec<PreviewProxy>,
    events: VecDeque<PreviewEvent>,
}

impl State {
    pub(super) fn resolve(
        &self,
        path: &Path,
        info: &MediaInfo,
        stream: Option<usize>,
    ) -> Option<PreviewProxy> {
        self.sources
            .resolve(path, info, stream)
            .filter(|source| !self.failed.contains(source))
    }

    pub(super) fn failed(&mut self, source: PreviewProxy, reason: PreviewFailure) {
        if self.failed.contains(&source) {
            return;
        }
        self.events.push_back(source.event(reason));
        self.failed.push(source);
    }
}

impl TimelinePlayer {
    /// Selects video-only preview representations without changing project, audio
    /// analysis, mixer or clock. A new descriptor is required to retry a failure.
    pub fn set_preview_sources(&mut self, sources: PreviewSources) {
        if self.preview.sources == sources {
            return;
        }
        self.preview
            .failed
            .retain(|failed| sources.contains(failed));
        self.preview.sources = sources;
        self.reconcile_preview_sources();
    }

    /// Notifications are separate from ordinary original-video decoder errors.
    pub fn take_preview_event(&mut self) -> Option<PreviewEvent> {
        self.preview.events.pop_front()
    }

    pub(super) fn reconcile_preview_sources(&mut self) {
        let mut changed = false;
        let project = &self.project;
        let preview = &self.preview;
        for (_, video) in self.videos.extract_if(|_, video| {
            let wanted = match &video.source {
                ClipSource::Media {
                    media,
                    video_stream,
                    ..
                } => project
                    .media(*media)
                    .and_then(|item| preview.resolve(&item.path, &item.info, *video_stream)),
                _ => None,
            };
            video.proxy != wanted
        }) {
            changed = true;
            // Dropping current/next here quarantines every old picture, including
            // exact seeks and sibling clips sharing a failed representation.
            self.closing.add(video.worker);
        }
        if changed {
            (self.repaint)();
        }
    }
}
