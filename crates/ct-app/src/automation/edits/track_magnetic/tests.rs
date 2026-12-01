use super::*;
use ct_model::{Clip, ClipSource, EditLinkId, SyncGroupId};

fn fixture() -> Timeline {
    let mut timeline = Timeline::with_tracks(3);
    for track in 0..2 {
        for start in [1000, 3000] {
            timeline
                .insert_clip(
                    track,
                    Clip::new(
                        Time::from_millis(start),
                        Time::from_millis(1000),
                        ClipSource::Color([20, 40, 60, 255]),
                        Time::ZERO,
                        None,
                    ),
                )
                .unwrap();
        }
    }
    for track in &mut timeline.tracks[..2] {
        track.clips[0].sync_group = Some(SyncGroupId(71));
        track.clips[1].sync_group = Some(SyncGroupId(72));
    }
    timeline.captions.add(
        Time::from_millis(1200),
        Time::from_millis(1700),
        "Retained manual cue".into(),
    );
    timeline.add_marker(Time::from_millis(2500), "Root marker");
    timeline
}

#[test]
fn magnetic_packing_matches_model_and_refusals_never_publish_a_partial_candidate() {
    let original = fixture();
    let target = original.tracks[0].id;
    let mut timeline = original.clone();
    set(&mut timeline, target, false).unwrap();
    assert_eq!(timeline, original, "equality must retain existing gaps");
    let mut expected = original.clone();
    expected.set_magnetic(0, true).unwrap();
    set(&mut timeline, target, true).unwrap();
    assert_eq!(timeline, expected);
    for track in &timeline.tracks[..2] {
        assert_eq!(track.clips[0].start, Time::ZERO);
        assert_eq!(track.clips[1].start, Time::from_millis(1000));
    }
    assert_eq!(
        (
            timeline.captions.cues[0].start,
            timeline.captions.cues[0].end
        ),
        (Time::from_millis(200), Time::from_millis(700))
    );
    let packed = timeline.clone();
    set(&mut timeline, target, true).unwrap();
    assert_eq!(timeline, packed);
    expected.set_magnetic(0, false).unwrap();
    set(&mut timeline, target, false).unwrap();
    assert_eq!(timeline, expected);
    assert_eq!(
        timeline.tracks[0].clips[0].start,
        Time::ZERO,
        "turning packing off does not restore gaps"
    );

    for reason in 0..9 {
        let mut timeline = original.clone();
        let mut id = target;
        match reason {
            0 => timeline.tracks[0].locked = true,
            1 => timeline.tracks[1].locked = true,
            2 => timeline.tracks[2].id = target,
            3 => timeline.tracks[1].clips[0].id = timeline.tracks[0].clips[0].id,
            4 => id = TrackId(u64::MAX),
            5 => {
                // A saved-sync follower has no room after packing: its unrelated
                // first clip already occupies the destination interval.
                timeline
                    .insert_clip(
                        1,
                        Clip::new(
                            Time::ZERO,
                            Time::from_millis(500),
                            ClipSource::Color([9; 4]),
                            Time::ZERO,
                            None,
                        ),
                    )
                    .unwrap();
            }
            6 => {
                timeline.tracks[0].clips[1].start = Time(i64::MAX - 1);
            }
            7 => {
                timeline.tracks[0].clips[0].duration = Time(i64::MAX / 2);
                timeline.tracks[0].clips[1].duration = Time(i64::MAX / 2);
                timeline.tracks[0].clips[1].start = Time(i64::MAX / 2);
            }
            8 => {
                for row in &mut timeline.tracks[..2] {
                    row.clips[0].sync_group = None;
                    row.clips[0].edit_link = Some(EditLinkId(81));
                }
            }
            _ => unreachable!(),
        }
        let before = timeline.clone();
        assert!(set(&mut timeline, id, true).is_err(), "reason {reason}");
        assert_eq!(timeline, before, "reason {reason}");
    }
    let mut crowded = Timeline::with_tracks(1);
    for index in 0..65 {
        crowded
            .insert_clip(
                0,
                Clip::new(
                    Time::from_millis(index * 1000),
                    Time::from_millis(1000),
                    ClipSource::Color([0; 4]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
    }
    let id = crowded.tracks[0].id;
    let before = crowded.clone();
    assert!(set(&mut crowded, id, true).is_err());
    assert_eq!(crowded, before);
}
