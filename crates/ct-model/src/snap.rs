//! Snapping of times to nearby edges, the playhead and markers.

use crate::time::Time;
use crate::timeline::{ClipId, MarkerAddress, Timeline};

/// Collects snap targets: clip edges (excluding `ignore`), markers, the playhead and zero.
pub fn snap_targets(timeline: &Timeline, ignore: &[ClipId], playhead: Time) -> Vec<Time> {
    collect_targets(timeline, ignore, playhead, None)
}

/// Excludes one dragged marker without removing another target at the same time.
pub fn snap_targets_except_marker(
    timeline: &Timeline,
    ignore: &[ClipId],
    playhead: Time,
    ignore_marker: &MarkerAddress,
) -> Vec<Time> {
    collect_targets(timeline, ignore, playhead, Some(ignore_marker))
}

fn collect_targets(
    timeline: &Timeline,
    ignore: &[ClipId],
    playhead: Time,
    ignore_marker: Option<&MarkerAddress>,
) -> Vec<Time> {
    let mut targets = vec![Time::ZERO, playhead];
    for track in &timeline.tracks {
        for clip in &track.clips {
            if !ignore.contains(&clip.id) {
                targets.push(clip.start);
                targets.push(clip.end());
            }
        }
    }
    targets.extend(
        timeline
            .resolved_markers()
            .into_iter()
            .filter(|marker| {
                ignore_marker != Some(&marker.address)
                    && !marker
                        .address
                        .path
                        .first()
                        .is_some_and(|id| ignore.contains(id))
                    && !(marker.address.path.is_empty()
                        && marker.address.clip.is_some_and(|id| ignore.contains(&id)))
            })
            .map(|marker| marker.time),
    );
    targets.sort();
    targets.dedup();
    targets
}

/// Nearest target within `threshold` of `t`.
pub fn snap(t: Time, targets: &[Time], threshold: Time) -> Option<Time> {
    targets
        .iter()
        .copied()
        .filter(|target| (*target - t).abs() <= threshold)
        .min_by_key(|target| (*target - t).abs())
}

/// Snaps a moving span (e.g. a dragged clip): tries both edges and returns the
/// adjusted start of the span, or `None` when nothing is in range.
pub fn snap_span(start: Time, duration: Time, targets: &[Time], threshold: Time) -> Option<Time> {
    let by_start = snap(start, targets, threshold).map(|t| (t - start, t));
    let by_end =
        snap(start + duration, targets, threshold).map(|t| (t - (start + duration), t - duration));
    match (by_start, by_end) {
        (Some(a), Some(b)) => Some(if a.0.abs() <= b.0.abs() { a.1 } else { b.1 }),
        (Some(a), None) => Some(a.1),
        (None, Some(b)) => Some(b.1),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::{Clip, ClipSource};

    fn ms(v: i64) -> Time {
        Time::from_millis(v)
    }

    #[test]
    fn nearest_target_within_threshold() {
        let targets = [ms(0), ms(1000), ms(1100)];
        assert_eq!(snap(ms(1040), &targets, ms(50)), Some(ms(1000)));
        assert_eq!(snap(ms(1060), &targets, ms(50)), Some(ms(1100)));
        assert_eq!(snap(ms(500), &targets, ms(50)), None);
    }

    #[test]
    fn span_snaps_by_the_closer_edge() {
        let targets = [ms(1000), ms(5000)];
        // Start is 30 ms away from 1000, end (start + 2000 = 2970) is far: snap start.
        assert_eq!(
            snap_span(ms(970), ms(2000), &targets, ms(50)),
            Some(ms(1000))
        );
        // End is 10 ms from 5000: snap end -> start becomes 3000.
        assert_eq!(
            snap_span(ms(2990), ms(2000), &targets, ms(50)),
            Some(ms(3000))
        );
        assert_eq!(snap_span(ms(2000), ms(500), &targets, ms(50)), None);
    }

    #[test]
    fn marker_exclusion_retains_coincident_edges_and_other_markers() {
        let mut timeline = Timeline::with_tracks(1);
        let own = timeline.add_marker(ms(1000), "Dragged");
        let address = MarkerAddress {
            path: Vec::new(),
            clip: None,
            id: own,
        };
        assert!(
            !snap_targets_except_marker(&timeline, &[], Time::ZERO, &address).contains(&ms(1000))
        );
        let other = timeline.add_marker(ms(1000), "Other");
        assert!(
            snap_targets_except_marker(&timeline, &[], Time::ZERO, &address).contains(&ms(1000))
        );
        timeline.remove_marker(other).unwrap();
        let clip = timeline
            .insert_clip(
                0,
                Clip::new(
                    ms(1000),
                    ms(2000),
                    ClipSource::Color([0; 4]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        assert!(
            snap_targets_except_marker(&timeline, &[], Time::ZERO, &address).contains(&ms(1000))
        );
        assert!(
            !snap_targets_except_marker(&timeline, &[clip], Time::ZERO, &address)
                .contains(&ms(1000))
        );
        let own = timeline
            .add_clip_marker(clip, ms(1500), "Dragged clip marker")
            .unwrap();
        timeline
            .add_clip_marker(clip, ms(2000), "Other clip marker")
            .unwrap();
        let address = MarkerAddress {
            path: Vec::new(),
            clip: Some(clip),
            id: own,
        };
        let targets = snap_targets_except_marker(&timeline, &[], Time::ZERO, &address);
        assert!(!targets.contains(&ms(1500)));
        assert!(
            targets.contains(&ms(1000)),
            "owning clip start remains a target"
        );
        assert!(
            targets.contains(&ms(3000)),
            "owning clip end remains a target"
        );
        assert!(
            targets.contains(&ms(2000)),
            "other marker in the same clip remains a target"
        );
    }

    #[test]
    fn targets_include_edges_markers_playhead() {
        let mut tl = Timeline::with_tracks(1);
        let id = tl
            .insert_clip(
                0,
                Clip {
                    id: crate::timeline::ClipId(0),
                    start: ms(1000),
                    duration: ms(500),
                    source: ClipSource::Color([0; 4]),
                    source_in: Time::ZERO,
                    source_len: None,
                    speed: Default::default(),
                    link: None,
                    sync_group: None,
                    edit_link: None,
                    auto_sync_disabled: false,
                    name: None,
                    markers: Vec::new(),
                    timed_layout: None,
                    transform: Default::default(),
                    audio: Default::default(),
                    transitions: Default::default(),
                    cursor: Default::default(),
                    effects: Default::default(),
                },
            )
            .unwrap();
        tl.add_marker(ms(3000), "");
        assert_eq!(
            snap_targets(&tl, &[], ms(2000)),
            vec![ms(0), ms(1000), ms(1500), ms(2000), ms(3000)]
        );
        assert_eq!(
            snap_targets(&tl, &[id], ms(2000)),
            vec![ms(0), ms(2000), ms(3000)]
        );
    }
}
