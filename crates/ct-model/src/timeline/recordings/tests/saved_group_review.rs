//! Findings of the review of the saved sync groups: Speed of Range on a packed magnetic
//! track and next to a cut, holding a frame of a copy that plays over its recording, and
//! the cost of moving many recordings.

use super::*;
use crate::FrameRate;
use crate::transition::{Transition, TransitionKind};

const RATE: FrameRate = FrameRate::FPS_30;

fn frames(n: i64) -> Time {
    Time(n * (crate::time::TICKS_PER_SECOND / 30))
}

/// A part of file `media` from source time 0, `len` long, at `start`.
fn media_part(
    media: u64,
    video: Option<usize>,
    audio: Option<usize>,
    start: Time,
    len: Time,
) -> Clip {
    Clip::new(
        start,
        len,
        ClipSource::Media {
            media: MediaId(media),
            video_stream: video,
            audio_stream: audio,
        },
        Time::ZERO,
        Some(len),
    )
}

/// A recording 1 ms in, `len` frames long with a webcam a frame longer, on tracks 0–3;
/// track 3 is magnetic and holds a color of a millisecond before the webcam, which
/// Speed of Range drops (faster, it would be shorter than a clip may be), so the track
/// packs and its webcam starts earlier than the other parts.
fn recording_after_a_blip(len: i64) -> (Timeline, Vec<ClipId>) {
    let mut tl = Timeline::with_tracks(4);
    tl.set_magnetic(3, true).unwrap();
    let blip = Clip::new(
        Time::ZERO,
        MIN_CLIP_DURATION,
        ClipSource::Color([255; 4]),
        Time::ZERO,
        None,
    );
    tl.insert_clip(3, blip).unwrap();
    let link = Some(tl.new_link_id());
    let at = Time::from_millis(1);
    let parts = [
        (1000, Some(0), None, len),
        (1000, None, Some(1), len),
        (1000, None, Some(2), len),
        (1100, Some(0), None, len + 1),
    ]
    .into_iter()
    .enumerate()
    .map(|(track, (media, video, audio, len))| {
        let clip = media_part(media, video, audio, at, frames(len));
        tl.insert_clip(track, Clip { link, ..clip }).unwrap()
    })
    .collect();
    (tl, parts)
}

#[test]
fn a_range_that_packs_a_magnetic_webcam_track_keeps_the_recording_on_one_clock() {
    let (mut tl, parts) = recording_after_a_blip(31);
    assert_eq!(
        sorted(tl.edit_group_ids(&[parts[0]])),
        sorted(parts.clone())
    );
    tl.speed_range(
        Time::ZERO,
        frames(61),
        Speed::from_factor(3.0),
        Some(RATE),
        None,
    )
    .unwrap();
    tl.validate().unwrap();
    assert!(tl.tracks[3].clips.iter().all(|clip| clip.id == parts[3]));
    // The recording follows its webcam where packing put it, all on one speed.
    assert!(in_sync(&tl, &parts), "{:?}", spans(&tl, &parts));
    assert_eq!(
        sorted(tl.edit_group_ids(&[parts[0]])),
        sorted(parts.clone())
    );
    tl.move_clips(&[parts[0]], frames(100), 0).unwrap();
    assert!(in_sync(&tl, &parts));
    tl.validate().unwrap();
}

#[test]
fn pieces_after_a_range_follow_a_packed_magnetic_part() {
    // The range ends inside the recording: the pieces after it, cut there, start where
    // packing puts the webcam's piece, as the pieces inside the range do.
    let (mut tl, parts) = recording_after_a_blip(120);
    tl.speed_range(
        Time::ZERO,
        frames(60),
        Speed::from_factor(3.0),
        Some(RATE),
        None,
    )
    .unwrap();
    tl.validate().unwrap();
    assert!(in_sync(&tl, &parts), "{:?}", spans(&tl, &parts));
    let after: Vec<ClipId> = tl
        .tracks
        .iter()
        .map(|track| track.clips.last().unwrap().id)
        .collect();
    assert!(after.iter().all(|id| !parts.contains(id)));
    assert!(in_sync(&tl, &after), "{:?}", spans(&tl, &after));
    assert_eq!(
        sorted(tl.edit_group_ids(&[after[0]])),
        sorted(after.clone())
    );
}

/// A 4 s recording without a webcam on tracks 0–2, split at 2 s, with a cross-fade
/// between the screen's halves: the right-hand halves, bottom up.
fn recording_cut_with_a_fade() -> (Timeline, Vec<ClipId>, Vec<ClipId>) {
    let mut tl = Timeline::with_tracks(3);
    let link = Some(tl.new_link_id());
    let lefts: Vec<ClipId> = [(Some(0), None), (None, Some(1)), (None, Some(2))]
        .into_iter()
        .enumerate()
        .map(|(track, (video, audio))| {
            let clip = media_part(1000, video, audio, Time::ZERO, frames(120));
            tl.insert_clip(track, Clip { link, ..clip }).unwrap()
        })
        .collect();
    let mut rights = tl.split(&[lefts[0]], frames(60)).unwrap();
    rights.sort_by_key(|id| tl.find(*id).unwrap().track);
    let fade = Transition {
        easing: None,
        kind: TransitionKind::Fade,
        duration: frames(6),
    };
    tl.set_transition(lefts[0], Edge::End, Some(fade)).unwrap();
    (tl, lefts, rights)
}

#[test]
fn a_range_starting_just_before_a_cut_keeps_the_halves_after_it_on_one_clock() {
    // Faster, the 4 ms of each left half in the range would be shorter than a clip may
    // be. The screen's goes back to its left half, which keeps its fade; so do the
    // others, and the right halves keep one clock.
    let (mut tl, lefts, rights) = recording_cut_with_a_fade();
    tl.speed_range(
        frames(60) - Time::from_millis(4),
        frames(100),
        Speed::from_factor(8.0),
        Some(RATE),
        None,
    )
    .unwrap();
    tl.validate().unwrap();
    assert!(in_sync(&tl, &rights), "{:?}", spans(&tl, &rights));
    assert!(in_sync(&tl, &lefts));
    assert_eq!(
        sorted(tl.edit_group_ids(&[rights[1]])),
        sorted(rights.clone())
    );
    tl.move_clips(&[rights[1]], frames(200), 0).unwrap();
    assert!(in_sync(&tl, &rights));
    tl.validate().unwrap();
}

#[test]
fn a_range_ending_just_after_a_cut_keeps_the_halves_after_it_on_one_clock() {
    // Mirrored at the range end: the 4 ms of each right half in the range go to the
    // pieces after the range, as the screen's (whose fade the left half shares) must.
    let (mut tl, _, rights) = recording_cut_with_a_fade();
    tl.speed_range(
        frames(20),
        frames(60) + Time::from_millis(4),
        Speed::from_factor(8.0),
        Some(RATE),
        None,
    )
    .unwrap();
    tl.validate().unwrap();
    let after: Vec<ClipId> = tl
        .tracks
        .iter()
        .map(|track| track.clips.last().unwrap().id)
        .collect();
    assert!(in_sync(&tl, &after), "{:?}", spans(&tl, &after));
    assert_eq!(
        sorted(tl.edit_group_ids(&[after[1]])),
        sorted(after.clone())
    );
    let middle: Vec<ClipId> = tl.tracks.iter().map(|track| track.clips[1].id).collect();
    assert!(in_sync(&tl, &middle));
    assert!(
        rights.iter().all(|id| after.contains(id)),
        "the pieces kept their ids"
    );
}

#[test]
fn holding_a_frame_of_a_copy_leaves_the_original_recording_playing() {
    // The copy plays over its recording from 1 s on, on the tracks above. Holding the
    // copy's first frame pauses the copy's sounds, not those of the recording, which
    // play the same files.
    let mut tl = Timeline::with_tracks(4);
    let original = record(&mut tl, 1, 0.0, Some(0.0));
    let content = tl.copy_clips(&[original[0]]);
    let copy = tl.paste(&content, s(1.0), 4).unwrap();
    let before = tl.clone();
    tl.hold_frame(copy[0], Edge::Start, s(2.0), RATE).unwrap();
    tl.validate().unwrap();
    for id in &original {
        assert_eq!(tl.clip(*id), before.clip(*id), "{id:?}");
    }
    assert_eq!(
        sorted(tl.edit_group_ids(&[original[1]])),
        sorted(original.clone())
    );
    assert!(in_sync(&tl, &copy));
    assert_eq!(spans(&tl, &copy), [(3.0, 7.0); 4]);
}

#[test]
fn moving_every_recording_costs_linear_time() {
    // A part of each recording selected, so every clip moves: four times the clips may
    // take about four times as long, not sixteen or more.
    let cost = |pieces: usize| {
        let tl = long_recording(pieces);
        let screens: Vec<ClipId> = tl.tracks[0].clips.iter().map(|clip| clip.id).collect();
        assert_eq!(tl.edit_group_ids(&screens).len(), 4 * pieces);
        fastest(|| {
            let mut next = tl.clone();
            next.move_clips(&screens, s(0.5), 0).unwrap();
            next
        })
    };
    let (small, large) = (cost(250), cost(1000));
    assert!(
        large < small * 10.0,
        "{large:.4} s for 4000 clips, {small:.4} s for 1000"
    );
}
