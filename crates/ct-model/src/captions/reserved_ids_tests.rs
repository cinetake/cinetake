use super::*;
use std::collections::HashSet;

#[test]
fn reserved_add_preserves_defaults_and_max_wrap_holes_across_removed_ids() {
    let mut ordinary = CaptionTrack::default();
    let mut reserved_lane = CaptionTrack::default();
    let mut reserved = HashSet::new();
    assert_eq!(
        ordinary.add(Time(-7), Time(-9), "Ordinary clamp".into()),
        reserved_lane.add_with_reserved(Time(-7), Time(-9), "Ordinary clamp".into(), &mut reserved)
    );
    assert_eq!(
        ordinary, reserved_lane,
        "shared ordinary add semantics and defaults"
    );
    let mut lane = CaptionTrack::default();
    lane.add(Time::ZERO, Time::from_millis(1), "Max-id input".into());
    lane.cues[0].id = CaptionId(u64::MAX);
    let before = lane.cues[0].clone();
    let mut reserved = HashSet::from([CaptionId(1), CaptionId(2), CaptionId(u64::MAX - 1)]);
    let start = Time(7);
    let end = start + Time::from_millis(1);
    let first = lane.add_with_reserved(start, end, "Exact ticks".into(), &mut reserved);
    assert_eq!(first, CaptionId(3));
    assert!(reserved.contains(&CaptionId(u64::MAX)));
    assert_eq!(lane.cue(before.id), Some(&before));
    let new = lane.cue(first).unwrap();
    assert_eq!((new.start, new.end), (start, end));
    assert_eq!(new.style, CaptionStyle::default());
    assert!(new.fade.is_none() && new.typewriter.is_none() && new.identifier.is_none());
    assert!(new.settings.is_empty());
    lane.cues.retain(|cue| cue.id != first);
    let next = lane.add_with_reserved(
        end,
        end + Time::from_millis(1),
        "Next".into(),
        &mut reserved,
    );
    assert_eq!(next, CaptionId(4));
    assert!(reserved.contains(&first) && reserved.contains(&next));
    lane.validate().unwrap();
}
