//! Transport jumps, range marks, loop playback and one-frame clip nudges.
use super::*;
use ct_model::timeline::{next_point, previous_point};

impl EditorApp {
    /// Where "previous/next edit point" (`markers == false`) or "previous/next
    /// marker" jumps from the playhead in the open timeline, if anywhere.
    pub(crate) fn jump_target(&self, markers: bool, forward: bool) -> Option<Time> {
        if self.preview.is_some() {
            return None;
        }
        let timeline = &self.project().timeline;
        let points = if markers {
            timeline.marker_times()
        } else {
            timeline.edit_points()
        };
        let at = self.state.playhead;
        if forward {
            next_point(&points, at)
        } else {
            previous_point(&points, at)
        }
    }

    pub(crate) fn jump(&mut self, markers: bool, forward: bool) {
        if let Some(time) = self.jump_target(markers, forward) {
            self.go_to_time(time);
        }
    }

    /// Moves the playhead (and a paused player) to `time` in the open timeline.
    pub(crate) fn go_to_time(&mut self, time: Time) {
        self.state.preview_time = None;
        self.seek_timeline(time);
    }

    /// The range after "Mark In" at the playhead: it keeps an end after the
    /// playhead, else it reaches to the end of the timeline.
    pub(crate) fn range_after_mark_in(&self) -> Option<(Time, Time)> {
        if self.preview.is_some() {
            return None;
        }
        let at = self.state.playhead;
        let end = match self.state.timeline.range {
            Some((_, end)) if end > at => end,
            _ => self.timeline_end(),
        };
        (at >= Time::ZERO && end > at).then_some((at, end))
    }

    /// The range after "Mark Out" at the playhead: it keeps a start before the
    /// playhead, else it starts at zero.
    pub(crate) fn range_after_mark_out(&self) -> Option<(Time, Time)> {
        if self.preview.is_some() {
            return None;
        }
        let at = self.state.playhead.min(self.timeline_end());
        let start = match self.state.timeline.range {
            Some((start, _)) if start < at => start,
            _ => Time::ZERO,
        };
        (at > start).then_some((start, at))
    }

    pub(crate) fn mark_range(&mut self, range: Option<(Time, Time)>) {
        if let Some(range) = range {
            self.state.timeline.range = Some(range);
        }
    }

    /// Loop playback repeats the range, or the whole timeline without one, up to
    /// the end of the content (where the player stops by itself). A narration
    /// recording plays straight through: its take must match the picture.
    pub(crate) fn loop_bounds(&self) -> Option<(Time, Time)> {
        if !self.state.timeline.loop_playback
            || self.preview.is_some()
            || ui::narration::in_progress(self)
        {
            return None;
        }
        let content_end = self.timeline_end();
        let (start, end) = self
            .state
            .timeline
            .range
            .unwrap_or((Time::ZERO, content_end));
        let end = end.min(content_end);
        (end > start).then_some((start, end))
    }

    /// Starting playback with a loop outside its bounds starts at the loop start.
    pub(crate) fn enter_loop_before_play(&mut self) {
        if self.player.is_playing() {
            return;
        }
        if let Some((start, end)) = self.loop_bounds()
            && !(start..end).contains(&self.state.playhead)
        {
            self.seek_timeline(start);
        }
    }

    /// Called after the player advanced from `before`: playback that crossed the
    /// loop end (or stopped at the content end) continues at the loop start. A
    /// jump past the end (a marker, Go to time) leaves the loop instead.
    pub(crate) fn wrap_loop(&mut self, was_playing: bool, before: Time) {
        let Some((start, end)) = self.loop_bounds() else {
            return;
        };
        if was_playing && before < end && self.player.position() >= end {
            self.seek_timeline(start);
            if !self.player.is_playing() {
                self.player.play();
            }
        }
    }

    pub(crate) fn toggle_loop(&mut self) {
        self.state.timeline.loop_playback = !self.state.timeline.loop_playback;
    }

    /// Sets snapping and remembers it for the next start.
    pub(crate) fn set_snapping(&mut self, on: bool) {
        self.state.timeline.snapping = on;
        if self.settings.snapping != on {
            self.settings.snapping = on;
            self.save_settings();
        }
    }

    /// One frame of the open timeline, signed by `frames`' direction.
    fn nudge_delta(&self, frames: i64) -> Time {
        let frame = self.frame_rate().frame_duration();
        if frames < 0 {
            Time::ZERO - frame
        } else {
            frame
        }
    }

    /// Whether `selection` can move by one frame: unlocked clips (with everything
    /// edited with them) that would not start before zero. Overlaps are found only
    /// when the move runs; it then refuses with a notice and changes nothing.
    pub(crate) fn can_nudge(&self, selection: &[ClipId], frames: i64) -> bool {
        if selection.is_empty() || self.is_focused_scope_locked() {
            return false;
        }
        let timeline = &self.project().timeline;
        let ids = timeline.edit_group_ids(selection);
        let delta = self.nudge_delta(frames);
        ids.iter().all(|id| {
            timeline.find(*id).is_some_and(|at| {
                let track = &timeline.tracks[at.track];
                !track.locked && track.clips[at.index].start + delta >= Time::ZERO
            })
        })
    }

    pub(crate) fn nudge(&mut self, frames: i64) {
        let selection = self.state.selection.clone();
        if !self.can_nudge(&selection, frames) {
            return;
        }
        let delta = self.nudge_delta(frames);
        let label = Action::from_nudge(frames).label();
        self.edit(&label, |project| {
            project.timeline.move_clips(&selection, delta, 0)
        });
    }
}

impl Action {
    fn from_nudge(frames: i64) -> Action {
        if frames < 0 {
            Action::NudgeLeft
        } else {
            Action::NudgeRight
        }
    }
}
