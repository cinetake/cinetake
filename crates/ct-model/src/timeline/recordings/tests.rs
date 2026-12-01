//! A recording placed as one clip per source is edited as one (R11 with E5).

use super::*;
use crate::{MediaId, Speed};

fn s(seconds: f64) -> Time {
    Time::from_seconds(seconds)
}

const FRAME: f64 = 1.0 / 30.0;

/// One part of a recording: `media` played from source time 0, `len` seconds of it.
fn part(media: u64, video: Option<usize>, audio: Option<usize>, start: f64, len: f64) -> Clip {
    Clip::new(
        s(start),
        s(len),
        ClipSource::Media {
            media: MediaId(media),
            video_stream: video,
            audio_stream: audio,
        },
        Time::ZERO,
        Some(s(len)),
    )
}

/// Places a 4 s recording at `start` as the editor does: the screen picture, the
/// microphone and the system audio of file `media` on tracks 0–2 and, with `camera`,
/// a webcam picture that much longer (in seconds) on track 3, all on one source clock.
fn record(tl: &mut Timeline, media: u64, start: f64, camera: Option<f64>) -> Vec<ClipId> {
    while tl.tracks.len() < 4 {
        tl.add_track(tl.tracks.len());
    }
    let link = Some(tl.new_link_id());
    let mut parts = vec![
        part(media, Some(0), None, start, 4.0),
        part(media, None, Some(1), start, 4.0),
        part(media, None, Some(2), start, 4.0),
    ];
    if let Some(extra) = camera {
        parts.push(part(media + 100, Some(0), None, start, 4.0 + extra));
    }
    parts
        .into_iter()
        .enumerate()
        .map(|(track, clip)| tl.insert_clip(track, Clip { link, ..clip }).unwrap())
        .collect()
}

/// (start, end) of each clip in seconds.
fn spans(tl: &Timeline, ids: &[ClipId]) -> Vec<(f64, f64)> {
    ids.iter()
        .map(|id| {
            let clip = tl.clip(*id).unwrap();
            (clip.start.as_seconds(), clip.end().as_seconds())
        })
        .collect()
}

/// Whether all `ids` show and play the same media time at every moment they share.
fn in_sync(tl: &Timeline, ids: &[ClipId]) -> bool {
    let first = tl.clip(ids[0]).unwrap();
    ids.iter().all(|id| {
        let clip = tl.clip(*id).unwrap();
        (clip.start, clip.source_in, clip.speed) == (first.start, first.source_in, first.speed)
    })
}

fn sorted(mut ids: Vec<ClipId>) -> Vec<ClipId> {
    ids.sort();
    ids
}

#[test]
fn cutting_one_part_cuts_the_recording_and_deleting_a_half_deletes_it_everywhere() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let screen = parts[0];
    // Selected alone, a part edits the whole recording.
    assert_eq!(
        sorted(tl.edit_group_ids(&[parts[2]])),
        sorted(parts.clone())
    );
    let rights = tl.split(&[screen], s(1.5)).unwrap();
    assert_eq!(rights.len(), 4, "every part is cut");
    assert!(in_sync(&tl, &parts) && in_sync(&tl, &rights));
    for id in &parts {
        assert_eq!(tl.clip(*id).unwrap().end(), s(1.5));
    }
    // Each half takes only its own half along.
    assert_eq!(
        sorted(tl.edit_group_ids(&[rights[2]])),
        sorted(rights.clone())
    );
    assert_eq!(
        sorted(tl.linked_partners(&[screen])),
        sorted(parts[1..].to_vec())
    );
    tl.delete_clips(&[rights[0]]).unwrap();
    assert_eq!(tl.all_clip_ids().len(), 4, "the right halves are gone");
    assert_eq!(spans(&tl, &parts[..3]), [(0.0, 1.5); 3]);
    tl.validate().unwrap();
}

#[test]
fn moving_or_trimming_one_part_moves_or_trims_every_part() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    tl.move_clips(&[parts[0]], s(4.0), 0).unwrap();
    let cam_end = 8.0 + FRAME;
    assert_eq!(
        spans(&tl, &parts),
        [(4.0, 8.0), (4.0, 8.0), (4.0, 8.0), (4.0, cam_end)]
    );
    // The end goes to one time; the webcam keeps its extra frame only at its media end.
    assert_eq!(tl.trim_end(parts[2], s(7.0)).unwrap(), s(7.0));
    assert_eq!(spans(&tl, &parts), [(4.0, 7.0); 4]);
    assert_eq!(tl.trim_end(parts[0], s(9.0)).unwrap(), s(8.0));
    assert_eq!(
        spans(&tl, &parts),
        [(4.0, 8.0), (4.0, 8.0), (4.0, 8.0), (4.0, cam_end)]
    );
    // Shortening never lengthens: the webcam's extra frame stays until a shorter end.
    assert_eq!(
        tl.trim_end(parts[3], s(8.0) + s(FRAME / 2.0)).unwrap(),
        s(8.0) + s(FRAME / 2.0)
    );
    assert_eq!(spans(&tl, &parts[..3]), [(4.0, 8.0); 3]);
    // One start for all of them, limited by every part's media.
    assert_eq!(tl.trim_start(parts[1], s(5.0)).unwrap(), s(5.0));
    assert!(in_sync(&tl, &parts));
    assert_eq!(tl.clip(parts[3]).unwrap().source_in, s(1.0));
    assert_eq!(tl.trim_start(parts[3], s(1.0)).unwrap(), s(4.0));
    assert!(in_sync(&tl, &parts));
    tl.validate().unwrap();
}

#[test]
fn a_neighbour_of_any_part_limits_the_edges_of_the_recording() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 2.0, None);
    tl.trim_end(parts[0], s(5.0)).unwrap();
    tl.trim_start(parts[0], s(3.0)).unwrap();
    // Music right after the microphone and before the system audio.
    tl.insert_clip(1, part(9, None, Some(0), 5.5, 2.0)).unwrap();
    tl.insert_clip(2, part(9, None, Some(0), 0.0, 2.5)).unwrap();
    assert_eq!(tl.trim_end(parts[0], s(7.0)).unwrap(), s(5.5));
    assert_eq!(tl.trim_start(parts[0], s(0.0)).unwrap(), s(2.5));
    assert_eq!(spans(&tl, &parts), [(2.5, 5.5); 3]);
    assert!(in_sync(&tl, &parts));
}

#[test]
fn ripple_deletes_keep_later_recordings_in_sync() {
    // A cut at 1 s, then the head of the first recording rippled away.
    let mut tl = Timeline::with_tracks(4);
    let first = record(&mut tl, 1, 0.0, Some(FRAME));
    let second = record(&mut tl, 2, 5.0, Some(FRAME));
    tl.split(&[first[0]], s(1.0)).unwrap();
    tl.ripple_delete_clips(&[first[0]]).unwrap();
    assert!(in_sync(&tl, &second));
    assert_eq!(tl.clip(second[0]).unwrap().start, s(4.0));
    // An intro before a recording on the lowest track only: the recording moves as one.
    let mut tl = Timeline::with_tracks(4);
    let intro = tl
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                s(1.0),
                ClipSource::Color([0; 4]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let parts = record(&mut tl, 1, 1.0, Some(FRAME));
    tl.ripple_delete_clips(&[intro]).unwrap();
    assert_eq!(spans(&tl, &parts[..3]), [(0.0, 4.0); 3]);
    assert!(in_sync(&tl, &parts));
    tl.validate().unwrap();
}

#[test]
fn packing_a_magnetic_lowest_track_carries_the_other_parts_along() {
    let mut tl = Timeline::with_tracks(4);
    let first = record(&mut tl, 1, 0.0, Some(0.0));
    let second = record(&mut tl, 2, 4.0, Some(0.0));
    tl.set_magnetic(0, true).unwrap();
    // Deleting a recording packs the next one's screen; its sounds and webcam follow.
    tl.delete_clips(&[first[1]]).unwrap();
    assert_eq!(tl.all_clip_ids().len(), 4);
    assert_eq!(spans(&tl, &second), [(0.0, 4.0); 4]);
    // A range deleted from every track: the cut tails and what follows move as one.
    let third = record(&mut tl, 3, 4.0, Some(0.0));
    tl.delete_range(s(1.0), s(2.0), None, false).unwrap();
    assert!(in_sync(&tl, &second) && in_sync(&tl, &third));
    let tails: Vec<_> = (0..4).map(|track| tl.tracks[track].clips[1].id).collect();
    assert!(in_sync(&tl, &tails));
    assert_eq!(spans(&tl, &tails), [(1.0, 3.0); 4]);
    assert_eq!(spans(&tl, &third), [(3.0, 7.0); 4]);
    // Trimming the start on the magnetic track keeps the start of every part.
    assert_eq!(tl.trim_start(third[2], s(4.0)).unwrap(), s(3.0));
    assert!(in_sync(&tl, &third));
    assert_eq!(spans(&tl, &third), [(3.0, 6.0); 4]);
    tl.validate().unwrap();
}

#[test]
fn turning_magnetic_inserting_and_reordering_carry_every_part() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 2.0, Some(FRAME));
    // Packing closes the gap before the screen: the other parts come along.
    tl.set_magnetic(0, true).unwrap();
    let cam_end = 4.0 + FRAME;
    assert_eq!(
        spans(&tl, &parts),
        [(0.0, 4.0), (0.0, 4.0), (0.0, 4.0), (0.0, cam_end)]
    );
    // A clip inserted before it on the magnetic track pushes the whole recording.
    let intro = Clip::new(
        Time::ZERO,
        s(1.0),
        ClipSource::Color([0; 4]),
        Time::ZERO,
        None,
    );
    let intro = tl.insert_clip(0, intro).unwrap();
    assert!(in_sync(&tl, &parts));
    assert_eq!(tl.clip(parts[2]).unwrap().start, s(1.0));
    // Dragged before the intro, the screen goes first and every part follows it.
    tl.move_clips(&[parts[1]], s(-1.0), 0).unwrap();
    assert!(in_sync(&tl, &parts));
    assert_eq!(tl.clip(parts[0]).unwrap().start, Time::ZERO);
    assert_eq!(tl.clip(intro).unwrap().start, s(4.0));
    // Dragged one track up, every part moves up a track.
    tl.add_track(4);
    tl.move_clips(&[parts[0]], Time::ZERO, 1).unwrap();
    let tracks: Vec<_> = parts.iter().map(|id| tl.find(*id).unwrap().track).collect();
    assert_eq!(tracks, [1, 2, 3, 4]);
    assert!(in_sync(&tl, &parts));
    tl.validate().unwrap();
}

#[test]
fn copies_of_a_recording_start_together_where_packing_puts_them() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(0.0));
    tl.set_magnetic(0, true).unwrap();
    let content = tl.copy_clips(&[parts[3]]);
    assert_eq!(content.clips.len(), 4, "the whole recording");
    let pasted = tl.paste(&content, s(10.0), 0).unwrap();
    assert_eq!(spans(&tl, &pasted), [(4.0, 8.0); 4]);
    assert!(in_sync(&tl, &pasted));
    tl.validate().unwrap();
}

#[test]
fn parts_without_room_to_follow_leave_the_timeline_unchanged() {
    let mut tl = Timeline::with_tracks(4);
    let intro = tl
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                s(1.0),
                ClipSource::Color([0; 4]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let parts = record(&mut tl, 1, 1.0, None);
    // Music before the microphone: the recording cannot move back as a whole.
    tl.insert_clip(1, part(9, None, Some(0), 0.0, 1.0)).unwrap();
    let before = tl.clone();
    assert_eq!(tl.ripple_delete_clips(&[intro]), Err(EditError::Overlap));
    assert_eq!(tl, before);
    assert!(in_sync(&tl, &parts));
}

#[test]
fn unlinked_and_locked_parts_stay_where_they_are() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, None);
    tl.unlink_clips(&[parts[1]]).unwrap();
    tl.move_clips(&[parts[0]], s(1.0), 0).unwrap();
    assert_eq!(spans(&tl, &parts), [(1.0, 5.0), (0.0, 4.0), (1.0, 5.0)]);
    tl.tracks[2].locked = true;
    assert_eq!(tl.edit_group_ids(&[parts[0]]), [parts[0]]);
    tl.delete_clips(&[parts[0]]).unwrap();
    assert_eq!(tl.all_clip_ids(), [parts[1], parts[2]]);
}

#[test]
fn half_of_a_cut_part_never_retimes_the_uncut_parts_of_its_file() {
    // As a project from before parts were cut together may hold them: the screen cut at
    // 2 s alone, its sounds whole.
    let mut tl = Timeline::with_tracks(2);
    let link = Some(tl.new_link_id());
    let left = tl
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
                ..part(1, None, Some(1), 0.0, 4.0)
            },
        )
        .unwrap();
    tl.tracks[1].locked = true;
    let right = tl.split(&[left], s(2.0)).unwrap()[0];
    tl.tracks[1].locked = false;
    assert!(tl.linked_partners(&[left]).is_empty());
    assert!(tl.linked_partners(&[right]).is_empty());
    assert_eq!(tl.linked_partners(&[microphone]), Vec::<ClipId>::new());
    tl.set_speed(&[left], Speed::from_factor(1.25), None)
        .unwrap();
    assert_eq!(tl.clip(microphone).unwrap().speed, Speed::NORMAL);
}

#[test]
fn dragging_an_edge_past_the_media_trims_every_part_and_holds_the_picture() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(0.0));
    tl.trim_end(parts[0], s(3.0)).unwrap();
    let rate = crate::FrameRate::FPS_30;
    assert_eq!(
        tl.extend_edge(parts[0], Edge::End, s(6.0), rate).unwrap(),
        s(6.0)
    );
    assert_eq!(spans(&tl, &parts), [(0.0, 4.0); 4]);
    let still = &tl.tracks[0].clips[1];
    assert!(still.is_still());
    assert_eq!((still.start, still.end()), (s(4.0), s(6.0)));
    tl.validate().unwrap();
}

// ---------------------------------------------------------------- review of the edit groups

#[test]
fn a_recording_copied_from_a_higher_part_pastes_on_any_track() {
    // Copied from the webcam (a click there also focuses its track) and pasted there.
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let content = tl.copy_clips(&[parts[3]]);
    let offsets: Vec<usize> = content.clips.iter().map(|(offset, _)| *offset).collect();
    assert_eq!(offsets, [0, 1, 2, 3], "bottom to top");
    let pasted = tl.paste(&content, s(10.0), 3).unwrap();
    let tracks: Vec<usize> = pasted
        .iter()
        .map(|id| tl.find(*id).unwrap().track)
        .collect();
    assert_eq!(tracks, [3, 4, 5, 6]);
    assert!(in_sync(&tl, &pasted));
    tl.validate().unwrap();
    // Without a webcam: copied from the system audio, the top part on three tracks.
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, None);
    tl.tracks.truncate(3);
    let content = tl.copy_clips(&[parts[2]]);
    let pasted = tl.paste(&content, s(10.0), 2).unwrap();
    assert_eq!(tl.tracks.len(), 5);
    assert!(in_sync(&tl, &pasted));
    // Copied clips with empty tracks between them: every missing track is added.
    let mut tl = Timeline::with_tracks(4);
    let low = tl.insert_clip(0, part(5, Some(0), None, 0.0, 2.0)).unwrap();
    let high = tl.insert_clip(3, part(6, Some(0), None, 0.0, 2.0)).unwrap();
    let content = tl.copy_clips(&[high, low]);
    let pasted = tl.paste(&content, s(10.0), 3).unwrap();
    let tracks: Vec<usize> = pasted
        .iter()
        .map(|id| tl.find(*id).unwrap().track)
        .collect();
    assert_eq!(tracks, [3, 6]);
    tl.validate().unwrap();
}

/// The parts of a 4 s recording with a webcam whose screen picture was cut at `at`
/// while the other tracks were locked: (left screen, right screen, microphone, system
/// audio, webcam).
fn screen_cut_alone(tl: &mut Timeline, at: f64) -> [ClipId; 5] {
    let parts = record(tl, 1, 0.0, Some(FRAME));
    for track in &mut tl.tracks[1..4] {
        track.locked = true;
    }
    let right = tl.split(&[parts[0]], s(at)).unwrap()[0];
    for track in &mut tl.tracks[1..4] {
        track.locked = false;
    }
    [parts[0], right, parts[1], parts[2], parts[3]]
}

#[test]
fn a_part_cut_alone_takes_no_whole_part_along() {
    let mut tl = Timeline::with_tracks(4);
    let [left, right, microphone, system, camera] = screen_cut_alone(&mut tl, 1.5);
    // The uncut parts still play in sync with each other; each half plays alone.
    assert_eq!(tl.edit_group_ids(&[left]), [left]);
    assert_eq!(tl.edit_group_ids(&[right]), [right]);
    assert_eq!(
        sorted(tl.edit_group_ids(&[camera])),
        sorted(vec![microphone, system, camera])
    );
    assert!(tl.linked_partners(&[left]).is_empty());
    let mut trimmed = tl.clone();
    trimmed.trim_end(left, s(1.0)).unwrap();
    assert_eq!(
        spans(&trimmed, &[left, microphone, system]),
        [(0.0, 1.0), (0.0, 4.0), (0.0, 4.0)]
    );
    let mut moved = tl.clone();
    moved.move_clips(&[camera], s(5.0), 0).unwrap();
    assert_eq!(spans(&moved, &[left, right]), [(0.0, 1.5), (1.5, 4.0)]);
    tl.delete_clips(&[left]).unwrap();
    assert_eq!(tl.all_clip_ids().len(), 4, "only the left half is gone");
    tl.validate().unwrap();
}

#[test]
fn an_uncut_webcam_takes_no_halves_of_the_other_parts_along() {
    // Cut with the webcam track locked: the screen, microphone and system audio halves.
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    tl.tracks[3].locked = true;
    let rights = tl.split(&[parts[0]], s(2.0)).unwrap();
    tl.tracks[3].locked = false;
    assert_eq!(rights.len(), 3);
    assert_eq!(tl.edit_group_ids(&[parts[3]]), [parts[3]]);
    assert_eq!(
        sorted(tl.edit_group_ids(&[parts[0]])),
        sorted(parts[..3].to_vec())
    );
    let mut moved = tl.clone();
    moved.move_clips(&[parts[3]], s(5.0), 0).unwrap();
    assert_eq!(
        spans(&moved, &parts[..3]),
        [(0.0, 2.0); 3],
        "not torn apart"
    );
    let mut deleted = tl.clone();
    deleted.delete_clips(&[parts[0]]).unwrap();
    assert!(deleted.clip(parts[3]).is_some(), "the webcam stays");
    assert_eq!(tl.delete_clips(&[parts[3]]).unwrap().len(), 1);
    assert_eq!(spans(&tl, &parts[..3]), [(0.0, 2.0); 3]);
}

#[test]
fn a_freeze_on_a_magnetic_sound_track_keeps_the_whole_sound_out_of_the_halves() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    tl.set_magnetic(1, true).unwrap();
    tl.freeze_frame(s(1.5), s(1.0)).unwrap();
    // The microphone on the magnetic track keeps playing uncut.
    assert_eq!(spans(&tl, &parts[..2]), [(0.0, 1.5), (0.0, 4.0)]);
    assert_eq!(
        sorted(tl.edit_group_ids(&[parts[0]])),
        sorted(vec![parts[0], parts[2], parts[3]])
    );
    let copied = tl.copy_clips(&[parts[0]]);
    assert!(copied.clips.iter().all(|(_, clip)| clip.duration == s(1.5)));
    tl.delete_clips(&[parts[0]]).unwrap();
    assert!(tl.clip(parts[1]).is_some(), "the whole microphone stays");
}

#[test]
fn a_tail_trimmed_part_changes_speed_with_its_recording() {
    // Older builds trimmed one clip: the screen with its system audio ends at 3 s, the
    // microphone of the same file still at 4 s.
    for webcam in [false, true] {
        let mut tl = Timeline::with_tracks(3);
        let link = Some(tl.new_link_id());
        let mut screen = Clip {
            link,
            ..part(1, Some(0), Some(2), 0.0, 4.0)
        };
        screen.duration = s(3.0);
        let screen = tl.insert_clip(0, screen).unwrap();
        let microphone = tl
            .insert_clip(
                1,
                Clip {
                    link,
                    ..part(1, None, Some(1), 0.0, 4.0)
                },
            )
            .unwrap();
        let mut expected = vec![microphone];
        if webcam {
            let camera = Clip {
                link,
                ..part(2, Some(0), None, 0.0, 4.0)
            };
            expected.push(tl.insert_clip(2, camera).unwrap());
        }
        let partners = tl.linked_partners(&[screen]);
        assert_eq!(partners, expected, "webcam {webcam}");
        let group = [vec![screen], partners].concat();
        tl.set_speed(&group, Speed::from_factor(2.0), None).unwrap();
        let at = |id: ClipId| tl.clip(id).unwrap().source_time(s(1.0));
        assert_eq!(at(microphone), at(screen), "webcam {webcam}");
    }
}

#[test]
fn recordings_on_a_magnetic_track_reorder_as_wholes() {
    for camera in [None, Some(0.0)] {
        let mut tl = Timeline::with_tracks(4);
        let first = record(&mut tl, 1, 0.0, camera);
        let second = record(&mut tl, 2, 4.0, camera);
        tl.set_magnetic(0, true).unwrap();
        tl.captions.add(s(5.0), s(7.0), "said in the second".into());
        // Dragged before the first one (by its picture or by a sound), the second
        // recording goes first and the first one follows it, every part in sync. Its
        // caption goes along once.
        for (dragged, delta) in [(second[0], -4.0), (second[1], -4.0), (first[0], 4.5)] {
            let mut tl = tl.clone();
            tl.move_clips(&[dragged], s(delta), 0).unwrap();
            assert!(in_sync(&tl, &first) && in_sync(&tl, &second));
            assert_eq!(tl.clip(second[0]).unwrap().start, Time::ZERO);
            assert_eq!(tl.clip(first[0]).unwrap().start, s(4.0));
            let cue = &tl.captions.cues[0];
            assert_eq!((cue.start, cue.end), (s(1.0), s(3.0)));
            tl.validate().unwrap();
        }
        // Not far enough to pass it: both stay as they are.
        let mut moved = tl.clone();
        moved.move_clips(&[second[0]], s(-2.5), 0).unwrap();
        assert_eq!(moved, tl);
    }
}

#[test]
fn a_split_of_a_part_on_a_locked_track_changes_nothing() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    tl.tracks[0].locked = true;
    let before = tl.clone();
    assert_eq!(tl.edit_group_ids(&[parts[0]]), [parts[0]]);
    assert!(tl.split(&[parts[0]], s(1.5)).is_err());
    assert_eq!(tl, before);
    assert_eq!(tl.delete_clips(&[parts[0]]), Err(EditError::Locked));
}

/// One 4-part recording cut into `pieces` pieces of 1 s, built directly: the four
/// clips of each piece share a sync group.
fn long_recording(pieces: usize) -> Timeline {
    let mut tl = Timeline::with_tracks(4);
    let link = Some(tl.new_link_id());
    let streams = [
        (1, Some(0), None),
        (1, None, Some(1)),
        (1, None, Some(2)),
        (2, Some(0), None),
    ];
    for piece in 0..pieces {
        let group = Some(tl.new_sync_group_id());
        for (track, (media, video, audio)) in streams.into_iter().enumerate() {
            let mut clip = part(media, video, audio, piece as f64, 1.0);
            clip.source_in = s(piece as f64);
            clip.source_len = Some(s(pieces as f64));
            clip.link = link;
            clip.sync_group = group;
            clip.id = tl.new_clip_id();
            tl.tracks[track].clips.push(clip);
        }
    }
    tl
}

/// The shortest of three runs of `f` ten times, in seconds.
fn fastest<T>(mut f: impl FnMut() -> T) -> f64 {
    (0..3)
        .map(|_| {
            let started = std::time::Instant::now();
            for _ in 0..10 {
                std::hint::black_box(f());
            }
            started.elapsed().as_secs_f64()
        })
        .fold(f64::MAX, f64::min)
}

#[test]
fn edit_groups_cost_grows_linearly_with_the_timeline() {
    // Measure in a fresh process so other model tests cannot leave allocator
    // state in this timing comparison. The same body, inputs and ratio below
    // still execute; a failing or zero-match child fails this parent case.
    const ISOLATED: &str = "CT_RECORDING_LINEAR_COST_ISOLATED";
    if std::env::var_os(ISOLATED).as_deref() != Some(std::ffi::OsStr::new("1")) {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "timeline::recordings::tests::edit_groups_cost_grows_linearly_with_the_timeline",
                "--exact",
                "--test-threads=1",
                "--nocapture",
            ])
            .env(ISOLATED, "1")
            .output()
            .expect("launch the owned timing-test process");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed; 0 failed;"),
            "isolated recording-cost test failed: {}\n{}\n{}",
            output.status,
            stdout.replace("test result:", "isolated result:"),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    // Four times the clips may take about four times as long, not sixteen or more.
    let costs = |pieces: usize| {
        let tl = long_recording(pieces);
        let all = tl.all_clip_ids();
        let last = tl.tracks[1].clips.last().unwrap().id;
        let group = tl.edit_group_ids(&[last]);
        assert_eq!(group.len(), 4);
        [
            fastest(|| tl.edit_group_ids(&all)),
            fastest(|| tl.copy_clips(&all)),
            // Drag frames of one piece and of its edge.
            fastest(|| {
                let mut next = tl.clone();
                next.move_clips(&group, s(0.5), 0).unwrap();
                next
            }),
            fastest(|| {
                let mut next = tl.clone();
                let end = next.clip(last).unwrap().end();
                next.trim_end(last, end - s(0.25)).unwrap();
                next
            }),
        ]
    };
    let small = costs(250);
    let large = costs(1000);
    let report: Vec<String> = ["groups", "copy", "drag", "edge drag"]
        .iter()
        .zip(small.iter().zip(large))
        .map(|(what, (small, large))| {
            format!("{what}: {large:.4} s for 4000 clips, {small:.4} s for 1000")
        })
        .collect();
    assert!(
        small
            .iter()
            .zip(large)
            .all(|(small, large)| large < small * 10.0),
        "{report:#?}"
    );
}

mod partial_hold;
mod partial_hold_property;
mod partial_hold_review;
mod saved_group_ids;
mod saved_group_review;
mod saved_group_second_review;
mod saved_group_third_review;
mod third_round;
