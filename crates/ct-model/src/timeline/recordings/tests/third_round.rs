//! Findings of the third review of the recording edit groups: freezes and holds that
//! magnetic tracks cannot follow, Speed of Range, edge drags past the media, magnetic
//! locked tracks, parts that cannot take a speed, webcams on alternating camera tracks,
//! stacked copies and pieces that replay media.

use super::*;
use crate::FrameRate;

const RATE: FrameRate = FrameRate::FPS_30;

/// Three 4 s recordings one after another on a magnetic lowest track, as the editor
/// places them: webcams a frame longer than the screen, so the webcams of neighbouring
/// recordings overlap by that frame and alternate between two tracks named "Camera".
fn three_placed_recordings() -> (Timeline, [Vec<ClipId>; 3]) {
    let mut tl = Timeline::with_tracks(5);
    let names = ["Screen", "Microphone", "System audio", "Camera", "Camera"];
    for (track, name) in names.iter().enumerate() {
        tl.tracks[track].name = Some(name.to_string());
    }
    tl.set_magnetic(0, true).unwrap();
    let recordings = [0usize, 1, 2].map(|n| {
        let link = Some(tl.new_link_id());
        let (media, start) = (n as u64 + 1, 4.0 * n as f64);
        [
            (0, part(media, Some(0), None, start, 4.0)),
            (1, part(media, None, Some(1), start, 4.0)),
            (2, part(media, None, Some(2), start, 4.0)),
            (
                3 + n % 2,
                part(media + 100, Some(0), None, start, 4.0 + FRAME),
            ),
        ]
        .into_iter()
        .map(|(track, clip)| tl.insert_clip(track, Clip { link, ..clip }).unwrap())
        .collect()
    });
    (tl, recordings)
}

#[test]
fn a_middle_recording_on_a_magnetic_track_goes_with_webcams_on_alternating_tracks() {
    let (tl, [first, second, third]) = three_placed_recordings();
    assert_eq!(tl.find(third[3]).unwrap().track, 3);
    // Deleted (by its microphone) or ripple deleted (by its screen): the third recording
    // takes its place, its webcam on the camera track the second one's left.
    for ripple in [false, true] {
        let mut tl = tl.clone();
        let removed = if ripple {
            tl.ripple_delete_clips(&[second[0]])
        } else {
            tl.delete_clips(&[second[1]])
        };
        assert_eq!(removed.map(|clips| clips.len()), Ok(4), "ripple {ripple}");
        assert!(in_sync(&tl, &first) && in_sync(&tl, &third));
        assert_eq!(tl.clip(third[0]).unwrap().start, s(4.0));
        assert_eq!(tl.find(third[3]).unwrap().track, 4);
        tl.validate().unwrap();
    }
}

#[test]
fn three_recordings_on_a_magnetic_track_reorder_with_webcams_on_alternating_tracks() {
    let (tl, [first, second, third]) = three_placed_recordings();
    let recordings = [&first, &second, &third];
    // Each drag, and where the recordings start afterwards.
    let drags = [
        (second[0], -4.0, [4.0, 0.0, 8.0]),
        (third[0], -4.0, [0.0, 8.0, 4.0]),
        (first[0], 4.5, [4.0, 0.0, 8.0]),
        (third[0], -8.0, [4.0, 8.0, 0.0]),
        (first[0], 10.5, [8.0, 0.0, 4.0]),
    ];
    for (dragged, delta, starts) in drags {
        let mut tl = tl.clone();
        let moved = tl.move_clips(&[dragged], s(delta), 0);
        assert_eq!(moved, Ok(()), "{dragged:?} by {delta}");
        for (recording, start) in recordings.iter().zip(starts) {
            assert!(in_sync(&tl, recording), "{dragged:?} by {delta}");
            let at = tl.clip(recording[0]).unwrap().start;
            assert_eq!(at, s(start), "{dragged:?} by {delta}");
        }
        tl.validate().unwrap();
    }
}

#[test]
fn retiming_a_copy_stacked_on_a_recording_leaves_the_recording_alone() {
    // Pasted at the playhead, which placement leaves at the recording's start.
    for extra in [FRAME, 0.0] {
        let mut tl = Timeline::with_tracks(4);
        let original = record(&mut tl, 1, 0.0, Some(extra));
        let content = tl.copy_clips(&[original[0]]);
        let copy = tl.paste(&content, Time::ZERO, 0).unwrap();
        let partners = tl.linked_partners(&[copy[0]]);
        assert_eq!(sorted(partners.clone()), sorted(copy[1..].to_vec()));
        let group = [vec![copy[0]], partners].concat();
        tl.set_speed(&group, Speed::from_factor(2.0), Some(RATE))
            .unwrap();
        for id in &original {
            assert_eq!(
                tl.clip(*id).unwrap().speed,
                Speed::NORMAL,
                "webcam +{extra}"
            );
        }
        assert!(in_sync(&tl, &copy));
        // Holding the copy's last frame holds the copy's screen alone.
        let mut held = tl.clone();
        let stills = held.hold_frames(&[copy[0]], Edge::End, s(0.5), RATE);
        assert_eq!(stills.map(|ids| ids.len()), Ok(1));
        assert!(in_sync(&held, &original));
    }
}

#[test]
fn a_piece_replaying_media_of_a_later_piece_does_not_cut_it_off_its_webcam() {
    let mut tl = Timeline::with_tracks(4);
    let left = record(&mut tl, 1, 0.0, Some(FRAME));
    let mut right = tl.split(&[left[0]], s(2.0)).unwrap();
    right.sort_by_key(|id| tl.find(*id).unwrap().track);
    tl.move_clips(&[right[0]], s(2.0), 0).unwrap();
    let group = [vec![right[0]], tl.linked_partners(&[right[0]])].concat();
    tl.set_speed(&group, Speed::from_factor(0.7), Some(RATE))
        .unwrap();
    assert_eq!(
        sorted(tl.edit_group_ids(&[right[0]])),
        sorted(right.clone())
    );
    // The left half now plays the media the right half plays, and more.
    tl.trim_end(left[0], s(4.0)).unwrap();
    assert_eq!(
        sorted(tl.edit_group_ids(&[right[0]])),
        sorted(right.clone())
    );
    let mut moved = tl.clone();
    moved.move_clips(&[right[1]], s(3.0), 0).unwrap();
    assert!(in_sync(&moved, &right));
    tl.delete_clips(&[right[0]]).unwrap();
    assert!(
        right.iter().all(|id| tl.clip(*id).is_none()),
        "the webcam goes too"
    );
}

#[test]
fn holding_a_picture_beyond_its_media_shortens_no_part() {
    // The screen dragged past its media end, with a webcam a frame or 2 s longer: the
    // webcam keeps playing as far as its media allows.
    for extra in [FRAME, 2.0] {
        let mut tl = Timeline::with_tracks(4);
        let parts = record(&mut tl, 1, 0.0, Some(extra));
        // Dragging the end to where it is (the detent at the media end) changes nothing.
        let before = tl.clone();
        assert_eq!(tl.trim_end(parts[0], s(4.0)), Ok(s(4.0)));
        assert_eq!(tl, before, "webcam +{extra}");
        assert_eq!(
            tl.extend_edge(parts[0], Edge::End, s(4.0), RATE),
            Ok(s(4.0))
        );
        assert_eq!(tl, before, "webcam +{extra}");
        assert_eq!(
            tl.extend_edge(parts[0], Edge::End, s(6.0), RATE),
            Ok(s(6.0))
        );
        assert_eq!(spans(&tl, &parts[..3]), [(0.0, 4.0); 3]);
        let camera = (0.0, (4.0 + extra).min(6.0));
        assert_eq!(spans(&tl, &parts[3..]), [camera], "webcam +{extra}");
        let still = &tl.tracks[0].clips[1];
        assert!(still.is_still());
        assert_eq!((still.start, still.end()), (s(4.0), s(6.0)));
        tl.validate().unwrap();
    }
    // A webcam that stopped early (6 s of a 10 s recording) dragged on to 8 s holds its
    // last frame; the screen and the sounds keep their 10 s.
    let mut tl = Timeline::with_tracks(4);
    let link = Some(tl.new_link_id());
    let parts: Vec<ClipId> = [
        part(1, Some(0), None, 0.0, 10.0),
        part(1, None, Some(1), 0.0, 10.0),
        part(1, None, Some(2), 0.0, 10.0),
        part(2, Some(0), None, 0.0, 6.0),
    ]
    .into_iter()
    .enumerate()
    .map(|(track, clip)| tl.insert_clip(track, Clip { link, ..clip }).unwrap())
    .collect();
    for t in [6.0, 8.0] {
        let mut dragged = tl.clone();
        assert_eq!(
            dragged.extend_edge(parts[3], Edge::End, s(t), RATE),
            Ok(s(t))
        );
        let expected = [(0.0, 10.0), (0.0, 10.0), (0.0, 10.0), (0.0, 6.0)];
        assert_eq!(spans(&dragged, &parts), expected, "dragged to {t}");
        let held = if t > 6.0 { 2 } else { 1 };
        assert_eq!(dragged.tracks[3].clips.len(), held);
    }
}

#[test]
fn a_locked_track_never_turns_magnetic() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 1.0, Some(0.0));
    for track in [3, 0] {
        let mut locked = tl.clone();
        locked.tracks[track].locked = true;
        let before = locked.clone();
        assert_eq!(locked.set_magnetic(track, true), Err(EditError::Locked));
        assert_eq!(locked, before);
    }
    assert_eq!(spans(&tl, &parts), [(1.0, 5.0); 4]);
}

#[test]
fn a_part_that_cannot_take_a_speed_keeps_its_recording_on_one_clock() {
    // The start dragged past the end: 1 ms of the screen and the sounds is left, a frame
    // more of the webcam. At 2× only the webcam would still fit.
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    tl.trim_start(parts[0], s(5.0)).unwrap();
    assert!(in_sync(&tl, &parts));
    let group = [vec![parts[0]], tl.linked_partners(&[parts[0]])].concat();
    assert_eq!(group.len(), 4);
    let before = tl.clone();
    let result = tl.set_speed(&group, Speed::from_factor(2.0), Some(RATE));
    assert_eq!(result, Err(EditError::Nothing));
    assert_eq!(tl, before);
    // Ctrl+drag of the webcam's end to 4 ms: the others cannot follow it to that speed.
    let end = tl.clip(parts[3]).unwrap().start + s(0.004);
    let group = [vec![parts[3]], tl.linked_partners(&[parts[3]])].concat();
    let result = tl.retime_edge(&group, Edge::End, end);
    assert_eq!(result, Err(EditError::SourceTooShort));
    assert_eq!(tl, before);
}

#[test]
fn a_range_played_faster_keeps_every_part_of_a_recording_on_one_speed() {
    // From 1 s to 1 s + 129 frames at 2×, over the end of a recording whose webcam is a
    // frame longer (the range of the Faster key between frame-snapped edges).
    let mut tl = Timeline::with_tracks(4);
    record(&mut tl, 1, 0.0, Some(FRAME));
    let end = s(1.0) + Time(129 * (crate::time::TICKS_PER_SECOND / 30));
    tl.speed_range(s(1.0), end, Speed::from_factor(2.0), Some(RATE), None)
        .unwrap();
    let middle: Vec<ClipId> = tl.tracks.iter().map(|track| track.clips[1].id).collect();
    assert!(in_sync(&tl, &middle));
    assert_eq!(
        sorted(tl.edit_group_ids(&[middle[0]])),
        sorted(middle.clone())
    );
    let mut split = tl.clone();
    assert_eq!(
        split.split(&[middle[0]], s(2.0)).map(|ids| ids.len()),
        Ok(4)
    );
    tl.validate().unwrap();
}

/// Two 4 s recordings one after another, with webcams a frame longer on tracks of their
/// own (as the editor places them), and track `magnetic` magnetic.
fn two_placed_recordings(magnetic: usize) -> (Timeline, [Vec<ClipId>; 2]) {
    let mut tl = Timeline::with_tracks(5);
    tl.set_magnetic(magnetic, true).unwrap();
    let recordings = [0usize, 1].map(|n| {
        let link = Some(tl.new_link_id());
        let (media, start) = (n as u64 + 1, 4.0 * n as f64);
        [
            (0, part(media, Some(0), None, start, 4.0)),
            (1, part(media, None, Some(1), start, 4.0)),
            (2, part(media, None, Some(2), start, 4.0)),
            (3 + n, part(media + 100, Some(0), None, start, 4.0 + FRAME)),
        ]
        .into_iter()
        .map(|(track, clip)| tl.insert_clip(track, Clip { link, ..clip }).unwrap())
        .collect()
    });
    (tl, recordings)
}

#[test]
fn holding_both_pictures_on_a_magnetic_track_keeps_the_next_recording_in_sync() {
    let (mut tl, [first, second]) = two_placed_recordings(0);
    // The time goes in at the webcam's end; the screen holds from its end on.
    tl.hold_frames(&[first[0], first[3]], Edge::End, s(0.5), RATE)
        .unwrap();
    assert!(in_sync(&tl, &first) && in_sync(&tl, &second));
    assert_eq!(tl.clip(second[0]).unwrap().start, s(4.5 + FRAME));
    tl.validate().unwrap();
}

#[test]
fn freezes_and_holds_that_a_magnetic_sound_track_cannot_follow_change_nothing() {
    // A freeze in the first of two recordings: the second one's microphone on a magnetic
    // track cannot move by the frozen time.
    let (mut tl, [first, second]) = two_placed_recordings(1);
    let before = tl.clone();
    assert_eq!(tl.freeze_frame(s(2.0), s(1.0)), Err(EditError::Overlap));
    assert_eq!(tl, before);
    // Holding the first frame of a recording: its microphone cannot wait for it.
    let held = tl.hold_frames(&[first[0]], Edge::Start, s(1.0), RATE);
    assert_eq!(held, Err(EditError::Overlap));
    assert_eq!(tl, before);
    assert!(in_sync(&tl, &first) && in_sync(&tl, &second));
    // A still lengthened before a recording whose microphone follows music on a magnetic
    // track.
    let mut tl = Timeline::with_tracks(3);
    let mut still = part(9, Some(0), None, 0.0, 1.0);
    still.speed = Speed::STILL;
    let still = tl.insert_clip(0, still).unwrap();
    tl.insert_clip(1, part(8, None, Some(0), 0.0, 1.0)).unwrap();
    let link = Some(tl.new_link_id());
    let parts: Vec<ClipId> = [
        part(1, Some(0), None, 1.0, 4.0),
        part(1, None, Some(1), 1.0, 4.0),
        part(1, None, Some(2), 1.0, 4.0),
    ]
    .into_iter()
    .enumerate()
    .map(|(track, clip)| tl.insert_clip(track, Clip { link, ..clip }).unwrap())
    .collect();
    tl.set_magnetic(1, true).unwrap();
    let before = tl.clone();
    assert_eq!(tl.set_still_length(still, s(2.0)), Err(EditError::Overlap));
    assert_eq!(tl, before);
    assert!(in_sync(&tl, &parts));
}

#[test]
fn a_freeze_pauses_a_microphone_recorded_into_a_file_of_its_own() {
    // The screen picture of file 1 and a microphone in file 2, as one recording.
    let mut tl = Timeline::with_tracks(2);
    let link = Some(tl.new_link_id());
    let screen = tl
        .insert_clip(
            0,
            Clip {
                link,
                ..part(1, Some(0), None, 0.0, 4.0)
            },
        )
        .unwrap();
    let microphone = tl
        .insert_clip(
            1,
            Clip {
                link,
                ..part(2, None, Some(0), 0.0, 4.0)
            },
        )
        .unwrap();
    tl.freeze_frame(s(2.0), s(1.0)).unwrap();
    assert_eq!(spans(&tl, &[screen, microphone]), [(0.0, 2.0); 2]);
    let rights: Vec<ClipId> = [0, 1]
        .map(|track| tl.tracks[track].clips.last().unwrap().id)
        .into();
    assert_eq!(spans(&tl, &rights), [(3.0, 5.0); 2]);
    assert!(in_sync(&tl, &rights));
    // A freeze a tick after the start drops the head that short: the recording then
    // starts after the still, the microphone too.
    let mut tl = Timeline::with_tracks(2);
    let link = Some(tl.new_link_id());
    let screen = tl
        .insert_clip(
            0,
            Clip {
                link,
                ..part(1, Some(0), None, 1.0, 4.0)
            },
        )
        .unwrap();
    let microphone = tl
        .insert_clip(
            1,
            Clip {
                link,
                ..part(2, None, Some(0), 1.0, 4.0)
            },
        )
        .unwrap();
    tl.freeze_frame(s(1.0) + Time(1), s(1.0)).unwrap();
    assert!(in_sync(&tl, &[screen, microphone]));
}

#[test]
fn a_freeze_that_leaves_a_recording_on_a_magnetic_sound_track_behind_changes_nothing() {
    // A tick after the start the freeze drops the parts' heads, so the recording would
    // start after the still while its microphone on a magnetic track stays.
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 1.0, Some(FRAME));
    tl.set_magnetic(1, true).unwrap();
    let before = tl.clone();
    let at = tl.clip(parts[0]).unwrap().start + Time(1);
    assert_eq!(tl.freeze_frame(at, s(1.0)), Err(EditError::Overlap));
    assert_eq!(tl, before);
    // In its middle, the microphone keeps playing: what is left of the recording
    // before the freeze stays in sync, the rest plays on without it.
    let stills = tl.freeze_frame(s(2.0), s(1.0)).unwrap();
    assert_eq!(stills.len(), 2);
    assert!(in_sync(&tl, &parts));
}
