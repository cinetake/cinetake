use super::*;
use crate::preview_sources::{PreviewEvent, PreviewProxy, PreviewSourceError};
use std::collections::VecDeque;

pub(super) struct State {
    path: PathBuf,
    info: MediaInfo,
    repaint: Repaint,
    requested: Option<PreviewProxy>,
    failed: bool,
    pub(super) closing: Vec<VideoWorker>,
    events: VecDeque<PreviewEvent>,
}

impl State {
    pub(super) fn new(path: PathBuf, info: MediaInfo, repaint: Repaint) -> Self {
        Self {
            path,
            info,
            repaint,
            requested: None,
            failed: false,
            closing: Vec::new(),
            events: VecDeque::new(),
        }
    }
}

impl MediaPlayer {
    /// Replaces only video. An invalid original binding leaves all state untouched.
    /// Repeating a failed descriptor does not retry it; select a new descriptor.
    pub fn set_preview_source(
        &mut self,
        source: Option<PreviewProxy>,
    ) -> Result<(), PreviewSourceError> {
        if source.as_ref().is_some_and(|source| {
            !source.matches(
                &self.preview.path,
                &self.preview.info,
                self.preview.info.video.first().map(|v| v.index),
            )
        }) {
            return Err(PreviewSourceError::MismatchedSource);
        }
        if self.preview.requested == source {
            return Ok(());
        }
        self.preview.requested = source;
        self.preview.failed = false;
        self.restart_preview_video();
        Ok(())
    }

    pub fn take_preview_event(&mut self) -> Option<PreviewEvent> {
        self.preview.events.pop_front()
    }

    /// A source switch clears current_frame immediately. Uploaded UI textures
    /// must also be cleared while it is None, never reused from the old source.
    fn restart_preview_video(&mut self) {
        let at = self.position();
        let playing = self.is_playing();
        if let Some(mut old) = self.video.take() {
            old.stop();
            self.preview.closing.push(old);
        }
        self.next = None;
        self.current = None;
        self.frame_serial += 1;
        self.generation += 1;
        if let Some(stream) = self.preview.info.video.first() {
            let proxy = self
                .preview
                .requested
                .clone()
                .filter(|_| !self.preview.failed);
            let video = VideoWorker::spawn_with_proxy(
                self.preview.path.clone(),
                Some(stream.index),
                proxy,
                self.preview.repaint.clone(),
            );
            video.set_max_size(self.max_frame_size);
            if playing {
                video.play_from(at, self.generation, None);
            } else {
                video.seek(at, self.generation);
            }
            self.video = Some(video);
        }
        (self.preview.repaint)();
    }

    pub(super) fn update_preview_source(&mut self) {
        self.preview.closing.retain(|video| !video.is_finished());
        let failure = self
            .video
            .as_ref()
            .and_then(VideoWorker::take_proxy_failure);
        if let Some(reason) = failure
            && let Some(source) = &self.preview.requested
        {
            self.preview.events.push_back(source.event(reason));
            self.preview.failed = true;
            self.restart_preview_video();
        }
    }
}
