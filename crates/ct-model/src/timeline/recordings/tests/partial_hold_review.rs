//! Independent boundary and ownership controls for partial recording holds.

use super::*;
use crate::FrameRate;

const RATE: FrameRate = FrameRate::FPS_30;

fn fixture(camera: Time, sound: Time) -> (Timeline, [ClipId; 3]) {
    let mut timeline = Timeline::with_tracks(3);
    let link = Some(timeline.new_link_id());
    let definitions = [
        (1, Some(0), None, s(4.0)),
        (1, None, Some(1), sound),
        (2, Some(0), None, camera),
    ];
    let ids = definitions.map(|(media, video_stream, audio_stream, duration)| {
        let track = timeline.all_clip_ids().len();
        let mut clip = Clip::new(
            Time::ZERO,
            duration,
            ClipSource::Media {
                media: MediaId(media),
                video_stream,
                audio_stream,
            },
            Time::ZERO,
            Some(s(4.0)),
        );
        clip.link = link;
        timeline.insert_clip(track, clip).unwrap()
    });
    let group = timeline.clip(ids[0]).unwrap().sync_group;
    assert!(group.is_some());
    assert!(
        ids.iter()
            .all(|id| timeline.clip(*id).unwrap().sync_group == group)
    );
    timeline.validate().unwrap();
    (timeline, ids)
}

fn short_camera() -> (Timeline, [ClipId; 3]) {
    fixture(s(2.0), s(4.0))
}

fn media_at(timeline: &Timeline, track: usize, at: Time) -> Option<Time> {
    timeline.tracks[track]
        .clip_at(at)
        .map(|clip| clip.source_time(at))
}

fn rejected_hold(timeline: &mut Timeline, ids: &[ClipId]) {
    timeline.validate().unwrap();
    let before = timeline.clone();
    assert_eq!(
        timeline.hold_frames(ids, Edge::End, s(0.5), RATE),
        Err(EditError::Overlap)
    );
    assert_eq!(
        *timeline, before,
        "including IDs and every earlier insertion event"
    );
    timeline.validate().unwrap();
}

#[test]
fn a_discarded_subminimum_sound_tail_does_not_become_a_resumed_pause() {
    let (mut timeline, ids) = fixture(s(2.0), s(2.0) + Time(1));
    timeline
        .hold_frame(ids[2], Edge::End, s(0.5), RATE)
        .unwrap();
    assert_eq!(timeline.clip(ids[1]).unwrap().end(), s(2.0));
    assert_eq!(media_at(&timeline, 0, s(2.25)), Some(s(2.25)));
    assert_eq!(media_at(&timeline, 1, s(2.75)), None);
    timeline.validate().unwrap();
}

#[test]
fn a_minimum_sound_tail_is_a_real_resumed_pause_and_refuses_partial_hold() {
    let (mut timeline, ids) = fixture(s(2.0), s(2.0) + MIN_CLIP_DURATION);
    rejected_hold(&mut timeline, &[ids[2]]);
}

#[test]
fn the_smallest_valid_camera_end_still_refuses_to_pause_its_playing_group() {
    // Group members share their start. An End hold cannot create a smaller head
    // through the public API without making the target clip itself invalid.
    let (mut timeline, ids) = fixture(MIN_CLIP_DURATION, s(4.0));
    rejected_hold(&mut timeline, &[ids[2]]);
}

#[test]
fn a_locked_unheld_picture_keeps_the_existing_opt_out_semantics() {
    let (mut timeline, ids) = short_camera();
    timeline.tracks[0].locked = true;
    let screen = timeline.clip(ids[0]).unwrap().clone();
    timeline
        .hold_frame(ids[2], Edge::End, s(0.5), RATE)
        .unwrap();
    let after = timeline.clip(ids[0]).unwrap();
    assert_eq!(
        (after.start, after.duration, after.source_in),
        (screen.start, screen.duration, screen.source_in)
    );
    assert_eq!(media_at(&timeline, 0, s(2.25)), Some(s(2.25)));
    assert_eq!(media_at(&timeline, 1, s(2.25)), None);
    assert_eq!(media_at(&timeline, 1, s(2.75)), Some(s(2.25)));
    timeline.validate().unwrap();
}

#[test]
fn magnetic_or_locked_sound_that_keeps_playing_does_not_trigger_refusal() {
    for magnetic in [true, false] {
        let (mut timeline, ids) = short_camera();
        timeline.tracks[1].magnetic = magnetic;
        timeline.tracks[1].locked = !magnetic;
        timeline
            .hold_frame(ids[2], Edge::End, s(0.5), RATE)
            .unwrap();
        for at in [s(2.25), s(2.75), s(3.75)] {
            assert_eq!(media_at(&timeline, 1, at), media_at(&timeline, 0, at));
        }
        assert_eq!(timeline.clip(ids[1]).unwrap().end(), s(4.0));
        timeline.validate().unwrap();
    }
}

#[test]
fn an_independent_copied_camera_does_not_pause_either_recordings_sounds() {
    let (mut timeline, ids) = short_camera();
    let copy = timeline
        .paste(&timeline.copy_clips(&[ids[0]]), Time::ZERO, 3)
        .unwrap();
    assert_eq!(copy.len(), 3);
    assert_ne!(
        timeline.clip(copy[0]).unwrap().sync_group,
        timeline.clip(ids[0]).unwrap().sync_group
    );
    timeline.unlink_clips(&[copy[2]]).unwrap();
    assert!(timeline.clip(copy[2]).unwrap().sync_group.is_none());
    timeline
        .hold_frame(copy[2], Edge::End, s(0.5), RATE)
        .unwrap();
    for at in [s(2.25), s(2.75), s(3.75)] {
        for track in [0, 1, 3, 4] {
            assert_eq!(media_at(&timeline, track, at), Some(at));
        }
    }
    timeline.validate().unwrap();
}

#[test]
fn a_static_group_member_stretches_without_becoming_an_unheld_video() {
    let (mut timeline, ids) = short_camera();
    let screen = &mut timeline.tracks[0].clips[0];
    screen.source = ClipSource::Color([51, 102, 153, 255]);
    screen.source_len = None;
    timeline.validate().unwrap();
    timeline
        .hold_frame(ids[2], Edge::End, s(0.5), RATE)
        .unwrap();
    assert_eq!(timeline.clip(ids[0]).unwrap().end(), s(4.5));
    assert_eq!(media_at(&timeline, 1, s(2.25)), None);
    timeline.validate().unwrap();
}

#[test]
fn a_later_successful_hold_event_is_rolled_back_when_an_earlier_event_conflicts() {
    let (mut timeline, ids) = short_camera();
    timeline.add_track(3);
    let later = timeline
        .insert_clip(3, part(10, Some(0), None, 6.0, 1.0))
        .unwrap();
    let mut positive = timeline.clone();
    assert_eq!(
        positive
            .hold_frames(&[later], Edge::End, s(0.5), RATE)
            .unwrap()
            .len(),
        1
    );
    rejected_hold(&mut timeline, &[later, ids[2]]);
}

#[test]
fn a_cut_recording_half_is_not_confused_with_its_following_group() {
    let (mut timeline, ids) = short_camera();
    let rights = timeline.split(&[ids[0]], s(1.0)).unwrap();
    assert_eq!(rights.len(), 3);
    assert_ne!(
        timeline.clip(ids[0]).unwrap().sync_group,
        timeline.clip(rights[0]).unwrap().sync_group
    );
    timeline
        .hold_frame(ids[2], Edge::End, s(0.5), RATE)
        .unwrap();
    for id in rights {
        let clip = timeline.clip(id).unwrap();
        assert_eq!(clip.start, s(1.5));
        assert_eq!(clip.source_in, s(1.0));
    }
    timeline.validate().unwrap();
}

#[test]
fn unknown_length_video_still_advances_and_cannot_be_left_under_a_partial_hold() {
    let (mut timeline, ids) = short_camera();
    timeline.tracks[0].clips[0].source_len = None;
    assert!(!timeline.clip(ids[0]).unwrap().can_hold_frame());
    assert_eq!(media_at(&timeline, 0, s(2.25)), Some(s(2.25)));
    rejected_hold(&mut timeline, &[ids[2]]);
}

#[test]
fn freeze_cannot_pause_sound_beside_an_unfreezable_advancing_group_picture() {
    let (mut timeline, _) = short_camera();
    timeline.tracks[0].clips[0].source_len = None;
    timeline.validate().unwrap();
    let before = timeline.clone();
    assert_eq!(
        timeline.freeze_frame(s(1.0), s(0.5)),
        Err(EditError::Overlap)
    );
    assert_eq!(timeline, before);
}

#[test]
fn relinked_ungrouped_sound_cannot_pause_beside_its_pictures_unheld_group_member() {
    let (mut timeline, ids) = short_camera();
    timeline.unlink_clips(&[ids[1]]).unwrap();
    assert!(timeline.clip(ids[1]).unwrap().sync_group.is_none());
    assert_eq!(
        timeline.clip(ids[0]).unwrap().sync_group,
        timeline.clip(ids[2]).unwrap().sync_group
    );
    timeline.link_clips(&[ids[1], ids[2]]).unwrap();
    rejected_hold(&mut timeline, &[ids[2]]);
}
