//! Findings of the third review of the saved sync groups: freezes and holds pausing a
//! sound explicitly linked to a picture that it does not play in sync with, or that
//! belongs to another sync group whose pictures go on.

use super::*;
use crate::FrameRate;

const RATE: FrameRate = FrameRate::FPS_30;

/// The media time track `track` plays at `t`.
fn media_at(tl: &Timeline, track: usize, t: Time) -> Option<Time> {
    tl.tracks[track].clip_at(t).map(|clip| clip.source_time(t))
}

/// Asserts that the sounds on `sounds` play what the picture on `screen` shows at each
/// of `times` (seconds).
fn assert_plays_along(tl: &Timeline, screen: usize, sounds: &[usize], times: &[f64], what: &str) {
    for t in times.iter().map(|t| s(*t)) {
        let shown = media_at(tl, screen, t);
        assert!(shown.is_some(), "{what}: track {screen} plays at {t:?}");
        for track in sounds {
            assert_eq!(
                media_at(tl, *track, t),
                shown,
                "{what}: track {track} at {t:?}"
            );
        }
    }
}

/// Asserts that `ids` still form one sync group.
fn assert_one_group(tl: &Timeline, ids: &[ClipId], what: &str) {
    let group = tl.clip(ids[0]).unwrap().sync_group;
    assert!(group.is_some(), "{what}: {ids:?} in no group");
    for id in ids {
        assert_eq!(tl.clip(*id).unwrap().sync_group, group, "{what}: {id:?}");
    }
}

#[test]
fn holding_a_picture_leaves_a_recording_part_linked_to_it_on_another_clock_playing() {
    // A picture of the recording's file shows its first 2 s from 0.5 s on, and the
    // recording's microphone is E13-linked to it. Holding the picture's last frame inserts
    // time at 2.5 s, which the recording's screen plays through: its microphone, on
    // another clock than the picture and in the recording's group, plays on with it.
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, None);
    let picture = Clip {
        start: s(0.5),
        ..part(1, Some(0), None, 0.0, 2.0)
    };
    let picture = tl.insert_clip(3, picture).unwrap();
    tl.link_clips(&[parts[1], picture]).unwrap();
    tl.hold_frame(picture, Edge::End, s(0.5), RATE).unwrap();
    tl.validate().unwrap();
    assert_plays_along(&tl, 0, &[1, 2], &[1.0, 2.75, 3.0, 3.9], "hold");
    assert_eq!(spans(&tl, &parts), [(0.0, 4.0); 3]);
    assert_one_group(&tl, &parts, "hold");
}

#[test]
fn holding_a_first_frame_linked_to_a_recording_part_on_another_clock_changes_nothing() {
    // The same picture and link; holding the picture's first frame inserts time at
    // 0.5 s, inside the recording, and moves the picture on. Its microphone keeps
    // playing with its screen, so the picture would move away from the microphone it
    // is linked to: the hold changes nothing, rather than cut the microphone off its
    // screen and its group.
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, None);
    let picture = Clip {
        start: s(0.5),
        ..part(1, Some(0), None, 0.0, 2.0)
    };
    let picture = tl.insert_clip(3, picture).unwrap();
    tl.link_clips(&[parts[1], picture]).unwrap();
    let before = tl.clone();
    assert_eq!(
        tl.hold_frame(picture, Edge::Start, s(0.5), RATE),
        Err(EditError::Overlap)
    );
    assert_eq!(tl, before);
    assert_plays_along(&tl, 0, &[1, 2], &[0.25, 0.75, 1.0, 3.9], "hold first frame");
    assert_one_group(&tl, &parts, "hold first frame");
}

#[test]
fn freezing_a_picture_leaves_a_recording_part_linked_to_it_on_another_clock_playing() {
    // The same picture and link; the recording's screen is on a locked track, so a freeze
    // at 1 s freezes the picture alone and the recording plays through it.
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, None);
    let picture = Clip {
        start: s(0.5),
        ..part(1, Some(0), None, 0.0, 2.0)
    };
    let picture = tl.insert_clip(3, picture).unwrap();
    tl.link_clips(&[parts[1], picture]).unwrap();
    tl.tracks[0].locked = true;
    tl.freeze_frame(s(1.0), s(0.5)).unwrap();
    tl.validate().unwrap();
    assert_plays_along(&tl, 0, &[1, 2], &[0.5, 1.25, 2.0, 3.9], "freeze");
    assert_eq!(spans(&tl, &parts), [(0.0, 4.0); 3]);
    assert_one_group(&tl, &parts, "freeze");
}

/// An inset of the recording's file at 1–3 s from `source_in` seconds into the file,
/// E13-linked to every part of the recording. The link holds the screen's last frame at
/// 4 s too; holding the inset's last frame for 1 s at 3 s must not cut the recording's
/// sounds there while its screen plays on.
fn hold_an_inset_linked_to_a_whole_recording(source_in: f64) {
    let what = format!("inset from {source_in} s");
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, None);
    let inset = Clip {
        start: s(1.0),
        source_in: s(source_in),
        source_len: Some(s(4.0)),
        ..part(1, Some(0), None, 0.0, 2.0)
    };
    let inset = tl.insert_clip(3, inset).unwrap();
    let all: Vec<ClipId> = parts.iter().copied().chain([inset]).collect();
    tl.link_clips(&all).unwrap();
    tl.hold_frame(inset, Edge::End, s(1.0), RATE).unwrap();
    tl.validate().unwrap();
    assert_plays_along(&tl, 0, &[1, 2], &[2.0, 3.0, 3.5, 3.9], &what);
    assert_eq!(spans(&tl, &parts), [(0.0, 4.0); 3], "{what}");
    assert_one_group(&tl, &parts, &what);
}

#[test]
fn holding_an_inset_on_another_clock_leaves_the_recording_linked_to_it_playing() {
    // The inset shows the file's first 2 s.
    hold_an_inset_linked_to_a_whole_recording(0.0);
}

#[test]
fn holding_an_inset_on_the_recording_clock_leaves_the_recording_linked_to_it_playing() {
    // The inset shows what the recording plays at the same time, but belongs to no
    // group: the recording's sounds pause with the recording's own pictures only.
    hold_an_inset_linked_to_a_whole_recording(1.0);
}

#[test]
fn holding_one_half_of_a_recording_leaves_the_other_half_playing() {
    // A recording cut at 2 s, its right half moved onto the tracks above to play from
    // 1 s on, all parts E13-linked. Holding the left screen's last frame inserts time at
    // 2 s, which the right half plays through: its sounds play on with its screen.
    let mut tl = Timeline::with_tracks(6);
    let left = record(&mut tl, 1, 0.0, None);
    let right = tl.split(&[left[0]], s(2.0)).unwrap();
    tl.move_clips(&[right[0]], s(-1.0), 3).unwrap();
    let tracks: Vec<usize> = right.iter().map(|id| tl.find(*id).unwrap().track).collect();
    assert_eq!(tracks, [3, 4, 5]);
    assert_eq!(spans(&tl, &right), [(1.0, 3.0); 3]);
    let all: Vec<ClipId> = left.iter().chain(&right).copied().collect();
    tl.link_clips(&all).unwrap();
    tl.hold_frame(left[0], Edge::End, s(0.5), RATE).unwrap();
    tl.validate().unwrap();
    assert_plays_along(&tl, 3, &[4, 5], &[1.5, 2.25, 2.5, 2.9], "right half");
    assert_eq!(spans(&tl, &right), [(1.0, 3.0); 3]);
    assert_one_group(&tl, &right, "right half");
    assert_one_group(&tl, &left, "left half");
}
