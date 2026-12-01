use super::*;
use ct_model::{Clip, ClipSource, Project, Time, audio::Ducking};

#[test]
fn track_height_changes_only_storage_canonicalizes_default_and_refuses_locked_or_ambiguous_ids() {
    let mut original = Project::default();
    let track = original.timeline.tracks[0].id;
    original
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Color([20, 40, 60, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let row = &mut original.timeline.tracks[0];
    row.name = Some("Retained track".into());
    row.volume = -0.0;
    row.hidden = true;
    row.muted = true;
    row.camera_exempt = true;
    row.ducking = Some(Ducking::default());
    let mut timeline = original.timeline.clone();
    let mut expected = timeline.clone();
    expected.tracks[0].height = Some(96);
    set(&mut timeline, track, Some(96)).unwrap();
    assert_eq!(timeline, expected);
    let bytes = serde_json::to_vec(&timeline).unwrap();
    set(&mut timeline, track, Some(96)).unwrap();
    assert_eq!(serde_json::to_vec(&timeline).unwrap(), bytes);
    set(&mut timeline, track, Some(58)).unwrap();
    assert_eq!(timeline, original.timeline);
    set(&mut timeline, track, None).unwrap();
    assert_eq!(timeline, original.timeline);
    for requested in [Some(0), Some(57), Some(241), Some(u16::MAX)] {
        assert!(set(&mut timeline, track, requested).is_err());
        assert_eq!(timeline, original.timeline);
    }
    for reason in 0..4 {
        let mut timeline = original.timeline.clone();
        let mut target = track;
        match reason {
            0 => timeline.tracks[0].locked = true,
            1 => timeline.tracks[1].id = track,
            2 => target = TrackId(0),
            3 => target = TrackId(u64::MAX),
            _ => unreachable!(),
        }
        let before = serde_json::to_vec(&timeline).unwrap();
        assert!(set(&mut timeline, target, None).is_err());
        assert!(set(&mut timeline, target, Some(58)).is_err());
        assert_eq!(serde_json::to_vec(&timeline).unwrap(), before);
    }
    let mut timeline = original.timeline;
    timeline.tracks[0].height = Some(0);
    set(&mut timeline, track, None).unwrap();
    assert!(
        timeline.tracks[0].height.is_none(),
        "reset repairs only raw saved height"
    );
}
