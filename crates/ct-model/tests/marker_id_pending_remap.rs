//! Target-only pending-authority witnesses; no production helper API.
use ct_model::{Clip, ClipId, ClipSource, Marker, MarkerId, Time, Timeline};

fn wrapped_below_pending_five() -> (Timeline, ClipId) {
    let mut value = serde_json::to_value(Timeline::with_tracks(1)).unwrap();
    value["next_id"] = 4_u64.into();
    let mut timeline: Timeline = serde_json::from_value(value).unwrap();
    let pending = timeline.new_clip_id();
    assert_eq!(pending, ClipId(5));
    timeline.markers.push(Marker {
        id: MarkerId(u64::MAX),
        time: Time::from_millis(250),
        label: "forces standalone remap across boundary".into(),
    });
    timeline.remap_ids();
    assert_eq!(timeline.tracks[0].id.0, 2);
    assert_eq!(timeline.markers[0].id, MarkerId(3));
    assert_eq!(serde_json::to_value(&timeline).unwrap()["next_id"], 3_u64);
    (timeline, pending)
}

#[test]
fn scalar_remap_starts_above_pending_authority_after_owner_wrap() {
    let (mut timeline, pending) = wrapped_below_pending_five();
    let before_marker = timeline.markers[0].clone();
    let mut counter = 0;
    timeline.remap_ids_from(&mut counter).unwrap();
    assert_eq!(timeline.tracks[0].id.0, 6);
    assert_eq!(timeline.markers[0].id, MarkerId(7));
    assert_eq!(counter, 7);
    assert_eq!(timeline.markers[0].time, before_marker.time);
    assert_eq!(timeline.markers[0].label, before_marker.label);
    assert_ne!(timeline.markers[0].id.0, pending.0);
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(1000),
        ClipSource::Color([31, 63, 127, 255]),
        Time::ZERO,
        None,
    );
    clip.id = pending;
    assert_eq!(timeline.insert_clip(0, clip.clone()).unwrap(), pending);
    assert_eq!(timeline.clip(pending), Some(&clip));
    assert_eq!(timeline.new_clip_id(), ClipId(8));
    timeline.validate().unwrap();
}

#[test]
fn cloned_owner_retains_pending_gap_after_standalone_remap_wraps_cursor() {
    let (original, pending) = wrapped_below_pending_five();
    let original_bytes = serde_json::to_vec(&original).unwrap();
    let mut copied = original.clone();
    assert_eq!(copied.new_clip_id(), ClipId(4));
    assert_eq!(copied.new_clip_id(), ClipId(6));
    assert_eq!(serde_json::to_vec(&original).unwrap(), original_bytes);
    assert!(original.clip(pending).is_none());
    assert_eq!(copied.tracks, original.tracks);
    assert_eq!(copied.markers, original.markers);
    for (i, id) in [pending, ClipId(4), ClipId(6)].into_iter().enumerate() {
        let mut clip = Clip::new(
            Time::from_millis(i as i64 * 1000),
            Time::from_millis(1000),
            ClipSource::Color([31, 63, 127, 255]),
            Time::ZERO,
            None,
        );
        clip.id = id;
        assert_eq!(copied.insert_clip(0, clip.clone()).unwrap(), id);
        assert_eq!(copied.clip(id), Some(&clip));
    }
    copied.validate().unwrap();
}
