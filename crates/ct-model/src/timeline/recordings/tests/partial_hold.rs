//! A partial hold must not pause a recording's sounds while its picture keeps playing.

use super::*;
use crate::FrameRate;

const RATE: FrameRate = FrameRate::FPS_30;

fn short_camera() -> (Timeline, Vec<ClipId>) {
    let mut timeline = Timeline::with_tracks(4);
    let parts = record(&mut timeline, 1, 0.0, Some(-2.0));
    let group = timeline.clip(parts[0]).unwrap().sync_group;
    assert!(group.is_some());
    assert!(parts.iter().all(|id| {
        let clip = timeline.clip(*id).unwrap();
        clip.sync_group == group && clip.edit_link.is_none()
    }));
    timeline.validate().unwrap();
    (timeline, parts)
}

fn media_at(timeline: &Timeline, track: usize, at: f64) -> Option<Time> {
    let at = s(at);
    timeline.tracks[track]
        .clip_at(at)
        .map(|clip| clip.source_time(at))
}

#[test]
fn holding_only_an_early_ended_camera_refuses_to_pause_the_playing_recording() {
    let (mut timeline, parts) = short_camera();
    let before = timeline.clone();
    assert_eq!(
        timeline.hold_frame(parts[3], Edge::End, s(0.5), RATE),
        Err(EditError::Overlap),
        "the unheld screen would play through the microphone's inserted silence"
    );
    assert_eq!(timeline, before, "a refused hold is completely atomic");
    assert!(in_sync(&timeline, &parts));
    for at in [1.0, 2.25, 3.0, 3.75] {
        for sound in [1, 2] {
            assert_eq!(media_at(&timeline, sound, at), media_at(&timeline, 0, at));
        }
    }
    timeline.validate().unwrap();
}

#[test]
fn holding_both_pictures_uses_the_latest_end_without_interrupting_the_recording() {
    let (mut timeline, parts) = short_camera();
    let originals: Vec<_> = parts
        .iter()
        .map(|id| timeline.clip(*id).unwrap().clone())
        .collect();
    let stills = timeline
        .hold_frames(&[parts[3], parts[0]], Edge::End, s(0.5), RATE)
        .unwrap();
    assert_eq!(stills.len(), 2);
    assert_eq!(spans(&timeline, &stills), [(2.0, 4.5), (4.0, 4.5)]);
    for original in originals {
        assert_eq!(timeline.clip(original.id), Some(&original));
    }
    for at in [2.25, 3.0, 3.75] {
        assert_eq!(media_at(&timeline, 0, at), Some(s(at)));
        for sound in [1, 2] {
            assert_eq!(media_at(&timeline, sound, at), Some(s(at)));
        }
    }
    timeline.validate().unwrap();
}

#[test]
fn holding_only_the_latest_picture_keeps_the_existing_single_still_behavior() {
    let (mut timeline, parts) = short_camera();
    let before = timeline.clone();
    let stills = timeline
        .hold_frames(&[parts[0]], Edge::End, s(0.5), RATE)
        .unwrap();
    assert_eq!(stills.len(), 1);
    assert_eq!(spans(&timeline, &stills), [(4.0, 4.5)]);
    for id in &parts {
        assert_eq!(timeline.clip(*id), before.clip(*id));
    }
    timeline.validate().unwrap();
}

#[test]
fn holding_one_first_frame_still_delays_every_original_part_together() {
    let (mut timeline, parts) = short_camera();
    let group = timeline.clip(parts[0]).unwrap().sync_group;
    let still = timeline
        .hold_frame(parts[3], Edge::Start, s(0.5), RATE)
        .unwrap();
    assert_eq!(spans(&timeline, &[still]), [(0.0, 0.5)]);
    assert_eq!(
        spans(&timeline, &parts),
        [(0.5, 4.5), (0.5, 4.5), (0.5, 4.5), (0.5, 2.5)]
    );
    assert!(
        parts
            .iter()
            .all(|id| timeline.clip(*id).unwrap().sync_group == group)
    );
    assert!(in_sync(&timeline, &parts));
    for at in [0.75, 1.5, 2.25, 3.0] {
        for sound in [1, 2] {
            assert_eq!(media_at(&timeline, sound, at), media_at(&timeline, 0, at));
        }
    }
    timeline.validate().unwrap();
}

#[test]
fn freeze_pauses_every_active_picture_but_does_not_revive_an_ended_camera() {
    for at in [1.0, 2.5] {
        let (mut timeline, parts) = short_camera();
        let camera_before = timeline.clip(parts[3]).unwrap().clone();
        let stills = timeline.freeze_frame(s(at), s(0.5)).unwrap();
        assert_eq!(stills.len(), if at < 2.0 { 2 } else { 1 });
        let screen = timeline.tracks[0].clip_at(s(at + 0.25)).unwrap();
        assert!(screen.is_still());
        assert_eq!(screen.source_time(s(at + 0.25)), s(at));
        for sound in [1, 2] {
            assert_eq!(media_at(&timeline, sound, at + 0.25), None);
            assert_eq!(
                media_at(&timeline, sound, at + 0.75),
                media_at(&timeline, 0, at + 0.75)
            );
        }
        if at > 2.0 {
            assert_eq!(timeline.clip(parts[3]), Some(&camera_before));
            assert_eq!(media_at(&timeline, 3, at + 0.25), None);
        }
        timeline.validate().unwrap();
    }
}
