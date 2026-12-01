//! Empty space between clips on one track, and the points transport commands jump to.
use super::*;

impl Timeline {
    /// The empty span `[start, end)` around `at` on `track`: from the end of the
    /// last clip before it (or zero) to the start of the next clip. `None` when
    /// `at` lies on a clip, after the last clip, or the track does not exist.
    pub fn gap_at(&self, track: usize, at: Time) -> Option<(Time, Time)> {
        let clips = &self.tracks.get(track)?.clips;
        if at < Time::ZERO || clips.iter().any(|clip| clip.contains(at)) {
            return None;
        }
        let start = clips
            .iter()
            .map(Clip::end)
            .filter(|end| *end <= at)
            .max()
            .unwrap_or(Time::ZERO);
        let end = clips
            .iter()
            .map(|clip| clip.start)
            .filter(|start| *start > at)
            .min()?;
        (end > start).then_some((start, end))
    }

    /// Closes the gap around `at` on `track`: every later clip on that track moves
    /// left by the gap's length, together with the clips edited with them (explicit
    /// links and sync groups, also on other tracks), exactly like moving them by
    /// hand. Returns the length removed.
    ///
    /// `Nothing` when there is no gap there (a clip at `at`, nothing after it, or a
    /// magnetic track, which never holds gaps); `Locked` for a locked track or
    /// partner; `Overlap` when a partner on another track has no room to move.
    pub fn close_gap(&mut self, track: usize, at: Time) -> EditResult<Time> {
        let lane = self.tracks.get(track).ok_or(EditError::NotFound)?;
        if lane.locked {
            return Err(EditError::Locked);
        }
        if lane.magnetic {
            return Err(EditError::Nothing);
        }
        let (start, end) = self.gap_at(track, at).ok_or(EditError::Nothing)?;
        let later: Vec<ClipId> = lane
            .clips
            .iter()
            .filter(|clip| clip.start >= end)
            .map(|clip| clip.id)
            .collect();
        let length = end - start;
        self.move_clips(&later, Time::ZERO - length, 0)?;
        Ok(length)
    }

    /// Clip starts and ends on every track, and zero, in order without repeats:
    /// the points "previous/next edit point" jumps between.
    pub fn edit_points(&self) -> Vec<Time> {
        let mut points: Vec<Time> = std::iter::once(Time::ZERO)
            .chain(
                self.tracks
                    .iter()
                    .flat_map(|track| &track.clips)
                    .flat_map(|clip| [clip.start, clip.end()]),
            )
            .collect();
        points.sort();
        points.dedup();
        points
    }

    /// Times of the timeline and clip markers shown in this timeline, in order
    /// without repeats.
    pub fn marker_times(&self) -> Vec<Time> {
        let mut times: Vec<Time> = self
            .resolved_marker_refs()
            .into_iter()
            .map(|marker| marker.time)
            .collect();
        times.sort();
        times.dedup();
        times
    }
}

/// The last of the sorted `points` before `t`.
pub fn previous_point(points: &[Time], t: Time) -> Option<Time> {
    points.iter().rev().copied().find(|point| *point < t)
}

/// The first of the sorted `points` after `t`.
pub fn next_point(points: &[Time], t: Time) -> Option<Time> {
    points.iter().copied().find(|point| *point > t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(seconds: f64) -> Time {
        Time::from_seconds(seconds)
    }

    fn color(start: f64, duration: f64) -> Clip {
        Clip::new(
            s(start),
            s(duration),
            ClipSource::Color([10, 20, 30, 255]),
            Time::ZERO,
            None,
        )
    }

    /// Track 0: [0,1) gap [1,3) [3,4) gap [4,6) [6,7). Track 1: [2,5).
    fn timeline() -> Timeline {
        let mut timeline = Timeline::with_tracks(2);
        for (start, duration) in [(0.0, 1.0), (3.0, 1.0), (6.0, 1.0)] {
            timeline.insert_clip(0, color(start, duration)).unwrap();
        }
        timeline.insert_clip(1, color(2.0, 3.0)).unwrap();
        timeline
    }

    fn starts(timeline: &Timeline, track: usize) -> Vec<Time> {
        timeline.tracks[track]
            .clips
            .iter()
            .map(|clip| clip.start)
            .collect()
    }

    #[test]
    fn finds_the_gap_around_a_time_but_not_on_clips_or_after_the_last() {
        let t = timeline();
        assert_eq!(t.gap_at(0, s(2.0)), Some((s(1.0), s(3.0))));
        assert_eq!(t.gap_at(0, s(1.0)), Some((s(1.0), s(3.0))), "a clip end");
        assert_eq!(t.gap_at(0, s(0.5)), None, "on a clip");
        assert_eq!(t.gap_at(0, s(3.0)), None, "a clip start is on the clip");
        assert_eq!(t.gap_at(0, s(8.0)), None, "after the last clip");
        assert_eq!(t.gap_at(1, s(1.0)), Some((Time::ZERO, s(2.0))), "leading");
        assert_eq!(t.gap_at(5, s(1.0)), None, "no such track");
    }

    #[test]
    fn closing_a_gap_moves_only_the_later_clips_of_that_track() {
        let mut t = timeline();
        assert_eq!(t.close_gap(0, s(2.0)), Ok(s(2.0)));
        assert_eq!(starts(&t, 0), vec![Time::ZERO, s(1.0), s(4.0)]);
        assert_eq!(starts(&t, 1), vec![s(2.0)], "other tracks stay");
        assert_eq!(t.close_gap(0, s(3.0)), Ok(s(2.0)));
        assert_eq!(starts(&t, 0), vec![Time::ZERO, s(1.0), s(2.0)]);
        assert_eq!(
            t.close_gap(0, s(2.5)),
            Err(EditError::Nothing),
            "no gap left"
        );
    }

    #[test]
    fn a_leading_gap_closes_to_zero() {
        let mut t = timeline();
        assert_eq!(t.close_gap(1, s(0.5)), Ok(s(2.0)));
        assert_eq!(starts(&t, 1), vec![Time::ZERO]);
    }

    #[test]
    fn closing_refuses_locked_and_magnetic_tracks_without_changes() {
        let mut t = timeline();
        t.tracks[0].locked = true;
        let before = t.clone();
        assert_eq!(t.close_gap(0, s(2.0)), Err(EditError::Locked));
        assert_eq!(t, before);
        t.tracks[0].locked = false;
        t.tracks[0].magnetic = true;
        assert_eq!(t.close_gap(0, s(2.0)), Err(EditError::Nothing));
    }

    #[test]
    fn linked_partners_on_other_tracks_move_along_or_the_close_is_refused() {
        let mut t = Timeline::with_tracks(2);
        t.insert_clip(0, color(0.0, 1.0)).unwrap();
        let video = t.insert_clip(0, color(3.0, 1.0)).unwrap();
        let audio = t.insert_clip(1, color(3.0, 1.0)).unwrap();
        t.link_clips(&[video, audio]).unwrap();
        let mut moved = t.clone();
        assert_eq!(moved.close_gap(0, s(2.0)), Ok(s(2.0)));
        assert_eq!(moved.clip(audio).unwrap().start, s(1.0), "partner follows");

        // A clip in the partner's way refuses the whole edit.
        t.insert_clip(1, color(1.5, 1.0)).unwrap();
        let before = t.clone();
        assert_eq!(t.close_gap(0, s(2.0)), Err(EditError::Overlap));
        assert_eq!(t, before);
    }

    #[test]
    fn edit_points_and_marker_times_are_sorted_without_repeats() {
        let mut t = timeline();
        assert_eq!(
            t.edit_points(),
            [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0].map(s).to_vec()
        );
        t.add_marker(s(4.5), "b");
        t.add_marker(s(1.5), "a");
        t.add_marker(s(4.5), "c");
        assert_eq!(t.marker_times(), vec![s(1.5), s(4.5)]);
        let points = t.marker_times();
        assert_eq!(previous_point(&points, s(4.5)), Some(s(1.5)));
        assert_eq!(previous_point(&points, s(1.5)), None);
        assert_eq!(next_point(&points, s(1.5)), Some(s(4.5)));
        assert_eq!(next_point(&points, s(4.5)), None);
    }
}
