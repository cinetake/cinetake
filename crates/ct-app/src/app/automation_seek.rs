//! Narrow view-only transport update for the authenticated automation service.
use super::EditorApp;
use ct_model::Time;

impl EditorApp {
    /// Refuse another preview/draft owner rather than closing or taking it over.
    /// The service has already validated its document reference and exact time.
    pub(crate) fn automation_seek_paused(&mut self, time: Time) -> bool {
        if !self.automation_view_ready() {
            return false;
        }
        if self.state.playhead == time && self.player.position() == time {
            return true;
        }
        // sync_player preserves existing decoder/analysis ownership and source
        // refresh behavior. No history, selection, range or settings are written.
        self.state.playhead = time;
        self.sync_player();
        true
    }

    /// Same non-consuming view admission for explicit range state.
    pub(crate) fn automation_range_ready(&self) -> bool {
        self.automation_view_ready()
    }

    fn automation_view_ready(&self) -> bool {
        use crate::silence_review::Phase;
        use crate::transcription_review::transcripts::{caption_append, reviewed_cut, span_review};
        if self.player.is_playing()
            || self.state.timeline.is_dragging()
            || self.preview.is_some()
            || self.state.preview_time.is_some()
            || self.alignment_review.owns_audition()
            || span_review::owns_audition(self)
            || reviewed_cut::owns_audition(self)
            || reviewed_cut::panel_view(self).is_some()
            || caption_append::is_open(self)
            || self.custom_color.is_open()
            || self.screenshot_tutorial.is_open()
            || self.screenshot_tutorial.busy()
            || matches!(self.silence_review.phase(), Phase::Pending | Phase::Ready)
            || matches!(
                self.silence_review.composition.phase(),
                Phase::Pending | Phase::Ready
            )
        {
            return false;
        }
        true
    }
}
