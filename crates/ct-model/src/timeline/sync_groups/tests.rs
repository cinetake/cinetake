//! The membership rules of saved sync groups: which edit decides membership, and how.

use super::*;
use crate::{Editor, FrameRate, MediaId, Project, Speed};

const FRAME: f64 = 1.0 / 30.0;
const RATE: FrameRate = FrameRate::FPS_30;

fn s(seconds: f64) -> Time {
    Time::from_seconds(seconds)
}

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

/// A 4 s recording at `start` placed as the editor places it: the screen picture, the
/// microphone and the system audio of file `media` on tracks 0–2 and, with `camera`, a
/// webcam picture that much longer (in seconds) on track 3.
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

fn title(start: f64, len: f64) -> Clip {
    Clip::new(
        s(start),
        s(len),
        ClipSource::Color([255; 4]),
        Time::ZERO,
        None,
    )
}

fn group(tl: &Timeline, id: ClipId) -> Option<SyncGroupId> {
    tl.clip(id).unwrap().sync_group
}

/// The groups of `ids`, which must all be the same one.
fn one_group(tl: &Timeline, ids: &[ClipId]) -> Option<SyncGroupId> {
    let first = group(tl, ids[0]);
    for id in ids {
        assert_eq!(group(tl, *id), first, "{id:?} of {ids:?}");
    }
    first
}

/// The clips holding sync group `g`, in id order.
fn members(tl: &Timeline, g: SyncGroupId) -> Vec<ClipId> {
    let mut ids: Vec<ClipId> = tl
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .filter(|clip| clip.sync_group == Some(g))
        .map(|clip| clip.id)
        .collect();
    ids.sort();
    ids
}

fn sorted(mut ids: Vec<ClipId>) -> Vec<ClipId> {
    ids.sort();
    ids
}

fn spans(tl: &Timeline, ids: &[ClipId]) -> Vec<(f64, f64)> {
    ids.iter()
        .map(|id| {
            let clip = tl.clip(*id).unwrap();
            (clip.start.as_seconds(), clip.end().as_seconds())
        })
        .collect()
}

/// The clip on `track` starting at `start` seconds.
fn at(tl: &Timeline, track: usize, start: f64) -> ClipId {
    tl.tracks[track]
        .clips
        .iter()
        .find(|clip| clip.start == s(start))
        .unwrap_or_else(|| panic!("no clip at {start} on track {track}"))
        .id
}

// ---------------------------------------------------------------- C.1 split

#[test]
fn placed_parts_share_one_group() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let g = one_group(&tl, &parts).expect("a group");
    assert_eq!(members(&tl, g), sorted(parts));
}

#[test]
fn the_right_pieces_of_a_split_share_one_new_group_and_the_left_pieces_keep_theirs() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let g = one_group(&tl, &parts).unwrap();
    let rights = tl.split(&[parts[2]], s(1.5)).unwrap();
    assert_eq!(rights.len(), 4);
    assert_eq!(one_group(&tl, &parts), Some(g));
    let right = one_group(&tl, &rights).expect("a group of the right pieces");
    assert_ne!(right, g);
    assert_eq!(members(&tl, g), sorted(parts.clone()));
    // Only the webcam a frame longer crosses the time: its piece alone gets no group.
    let lone = tl
        .split(&[parts[0]], s(4.0 + FRAME / 2.0))
        .unwrap_or_default();
    assert!(lone.is_empty(), "the right pieces start at 1.5 s");
    let lone = tl.split(&[rights[0]], s(4.0 + FRAME / 2.0)).unwrap();
    assert_eq!(lone.len(), 1);
    assert_eq!(group(&tl, lone[0]), None);
    assert_eq!(members(&tl, right), sorted(rights));
    tl.validate().unwrap();
}

#[test]
fn a_locked_member_crossing_a_split_leaves_and_two_locked_members_keep_a_group_of_their_own() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let g = one_group(&tl, &parts).unwrap();
    tl.tracks[1].locked = true;
    let rights = tl.split(&[parts[0]], s(2.0)).unwrap();
    assert_eq!(group(&tl, parts[1]), None, "the microphone left");
    assert_eq!(members(&tl, g), sorted(vec![parts[0], parts[2], parts[3]]));
    assert!(one_group(&tl, &rights).is_some());
    // Two locked members crossing the cut leave together.
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let g = one_group(&tl, &parts).unwrap();
    tl.tracks[1].locked = true;
    tl.tracks[2].locked = true;
    let rights = tl.split(&[parts[0]], s(2.0)).unwrap();
    let left_behind = one_group(&tl, &parts[1..3]).expect("a group of their own");
    assert_ne!(left_behind, g);
    assert_ne!(Some(left_behind), group(&tl, rights[0]));
    assert_eq!(members(&tl, g), sorted(vec![parts[0], parts[3]]));
    tl.validate().unwrap();
}

#[test]
fn a_webcam_ending_before_the_cut_or_overhanging_it_by_less_than_a_millisecond_stays_left() {
    // A webcam that stopped at 3 s, cut at 3.5 s; one 0.5 ms longer than the cut.
    for (camera, at) in [(-1.0, 3.5), (-1.9995, 2.0)] {
        let mut tl = Timeline::with_tracks(4);
        let parts = record(&mut tl, 1, 0.0, Some(camera));
        let g = one_group(&tl, &parts).unwrap();
        let rights = tl.split(&[parts[0]], s(at)).unwrap();
        assert_eq!(rights.len(), 3, "webcam {camera}");
        assert_eq!(members(&tl, g), sorted(parts.clone()), "webcam {camera}");
        tl.validate().unwrap();
    }
}

#[test]
fn a_split_before_the_group_start_plus_a_millisecond_changes_no_group() {
    let mut tl = Timeline::with_tracks(5);
    let parts = record(&mut tl, 1, 1.0, Some(FRAME));
    let color = tl.insert_clip(4, title(0.0, 3.0)).unwrap();
    let g = one_group(&tl, &parts).unwrap();
    let rights = tl.split(&[parts[0], color], s(1.0005)).unwrap();
    assert_eq!(rights.len(), 1, "only the color is cut");
    assert_eq!(members(&tl, g), sorted(parts));
    assert_eq!(group(&tl, rights[0]), None);
}

// ---------------------------------------------------------------- C.2 / C.3 delete

#[test]
fn deleting_the_unlocked_members_drops_a_lone_locked_members_group() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    tl.tracks[1].locked = true;
    assert_eq!(tl.delete_clips(&[parts[0]]).unwrap().len(), 3);
    assert_eq!(group(&tl, parts[1]), None);
    // Two members left behind keep their group.
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let g = one_group(&tl, &parts).unwrap();
    tl.tracks[1].locked = true;
    tl.tracks[2].locked = true;
    assert_eq!(tl.delete_clips(&[parts[3]]).unwrap().len(), 2);
    assert_eq!(members(&tl, g), sorted(parts[1..3].to_vec()));
}

#[test]
fn ripple_deletes_keep_the_groups_of_later_recordings() {
    let mut tl = Timeline::with_tracks(4);
    let first = record(&mut tl, 1, 0.0, Some(FRAME));
    let second = record(&mut tl, 2, 5.0, Some(FRAME));
    let g = one_group(&tl, &second).unwrap();
    tl.ripple_delete_clips(&[first[0]]).unwrap();
    assert_eq!(spans(&tl, &second[..1]), [(1.0, 5.0)]);
    assert_eq!(members(&tl, g), sorted(second));
}

// ---------------------------------------------------------------- C.4 range delete

#[test]
fn a_range_deleted_from_every_track_gives_the_pieces_after_it_a_new_group() {
    for ripple in [false, true] {
        let mut tl = Timeline::with_tracks(4);
        let parts = record(&mut tl, 1, 0.0, Some(FRAME));
        let g = one_group(&tl, &parts).unwrap();
        tl.delete_range(s(1.0), s(2.0), None, ripple).unwrap();
        let after = if ripple { 1.0 } else { 2.0 };
        let rights: Vec<ClipId> = (0..4).map(|track| at(&tl, track, after)).collect();
        assert_eq!(members(&tl, g), sorted(parts), "ripple {ripple}");
        let right = one_group(&tl, &rights).expect("a group after the range");
        assert_ne!(right, g);
        tl.validate().unwrap();
    }
}

#[test]
fn a_range_starting_before_a_recording_separates_the_pieces_after_it() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 1.0, Some(FRAME));
    let g = one_group(&tl, &parts).unwrap();
    tl.delete_range(s(0.5), s(2.0), None, false).unwrap();
    assert!(
        members(&tl, g).is_empty(),
        "the pieces inside the range are gone"
    );
    let rights: Vec<ClipId> = (0..4).map(|track| at(&tl, track, 2.0)).collect();
    assert!(one_group(&tl, &rights).is_some());
    tl.validate().unwrap();
}

#[test]
fn a_range_on_chosen_tracks_leaves_the_members_on_the_other_tracks_out() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, None);
    let g = one_group(&tl, &parts).unwrap();
    tl.delete_range(s(1.0), s(2.0), Some(&[0, 1]), false)
        .unwrap();
    assert_eq!(group(&tl, parts[2]), None, "the system audio left");
    assert_eq!(members(&tl, g), sorted(parts[..2].to_vec()));
    let rights = [at(&tl, 0, 2.0), at(&tl, 1, 2.0)];
    assert!(one_group(&tl, &rights).is_some());
    // The whole system audio no longer follows the pieces.
    tl.move_clips(&[parts[0]], s(5.0), 0).unwrap();
    assert_eq!(spans(&tl, &parts), [(5.0, 6.0), (5.0, 6.0), (0.0, 4.0)]);
    tl.validate().unwrap();
}

// ---------------------------------------------------------------- C.5 move

#[test]
fn reordering_recordings_on_a_magnetic_track_keeps_their_groups() {
    let mut tl = Timeline::with_tracks(4);
    let first = record(&mut tl, 1, 0.0, Some(0.0));
    let second = record(&mut tl, 2, 4.0, Some(0.0));
    tl.set_magnetic(0, true).unwrap();
    let (a, b) = (
        one_group(&tl, &first).unwrap(),
        one_group(&tl, &second).unwrap(),
    );
    tl.move_clips(&[second[1]], s(-4.0), 0).unwrap();
    assert_eq!(tl.clip(second[0]).unwrap().start, Time::ZERO);
    assert_eq!(members(&tl, a), sorted(first));
    assert_eq!(members(&tl, b), sorted(second));
    tl.validate().unwrap();
}

#[test]
fn a_locked_member_left_behind_by_a_move_leaves() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let g = one_group(&tl, &parts).unwrap();
    tl.tracks[1].locked = true;
    tl.move_clips(&[parts[0]], s(1.0), 0).unwrap();
    tl.tracks[1].locked = false;
    assert_eq!(group(&tl, parts[1]), None);
    assert_eq!(members(&tl, g), sorted(vec![parts[0], parts[2], parts[3]]));
    assert_eq!(tl.edit_group_ids(&[parts[1]]), [parts[1]]);
}

// ---------------------------------------------------------------- C.6 trims

#[test]
fn end_trims_with_locked_partners_keep_membership() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let g = one_group(&tl, &parts).unwrap();
    tl.tracks[3].locked = true;
    assert_eq!(tl.trim_end(parts[0], s(3.0)), Ok(s(3.0)));
    tl.tracks[3].locked = false;
    assert_eq!(members(&tl, g), sorted(parts.clone()));
    assert_eq!(spans(&tl, &parts[3..]), [(0.0, 4.0 + FRAME)]);
}

#[test]
fn a_start_trim_leaves_a_locked_member_out() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let g = one_group(&tl, &parts).unwrap();
    tl.tracks[3].locked = true;
    assert_eq!(tl.trim_start(parts[0], s(1.0)), Ok(s(1.0)));
    assert_eq!(group(&tl, parts[3]), None);
    assert_eq!(members(&tl, g), sorted(parts[..3].to_vec()));
}

#[test]
fn the_still_of_an_edge_drag_belongs_to_no_group() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(0.0));
    let g = one_group(&tl, &parts).unwrap();
    tl.extend_edge(parts[0], Edge::End, s(6.0), RATE).unwrap();
    let still = &tl.tracks[0].clips[1];
    assert!(still.is_still());
    assert_eq!(still.sync_group, None);
    assert_eq!(members(&tl, g), sorted(parts));
}

// ---------------------------------------------------------------- C.7 speed

#[test]
fn a_part_retimed_alone_leaves_and_setting_the_speed_back_couples_nothing() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(0.0));
    let g = one_group(&tl, &parts).unwrap();
    // With its partners, every part keeps its group.
    let all = [vec![parts[0]], tl.linked_partners(&[parts[0]])].concat();
    tl.set_speed(&all, Speed::from_factor(2.0), None).unwrap();
    assert_eq!(members(&tl, g), sorted(parts.clone()));
    // Alone (a caller that skips the partners), it leaves.
    tl.set_speed(&[parts[0]], Speed::NORMAL, None).unwrap();
    assert_eq!(group(&tl, parts[0]), None);
    assert_eq!(members(&tl, g), sorted(parts[1..].to_vec()));
    let rest = parts[1..].to_vec();
    tl.set_speed(&rest, Speed::NORMAL, None).unwrap();
    assert_eq!(group(&tl, parts[0]), None, "back on one clock, still out");
    assert_eq!(tl.edit_group_ids(&[parts[0]]), [parts[0]]);
}

// ---------------------------------------------------------------- C.8 Speed of Range

#[test]
fn the_pieces_of_a_recording_inside_a_faster_range_form_one_group_on_one_speed() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let g = one_group(&tl, &parts).unwrap();
    tl.speed_range(s(1.0), s(2.0), Speed::from_factor(2.0), Some(RATE), None)
        .unwrap();
    let middle: Vec<ClipId> = (0..4).map(|track| tl.tracks[track].clips[1].id).collect();
    let after: Vec<ClipId> = (0..4).map(|track| tl.tracks[track].clips[2].id).collect();
    let inside = one_group(&tl, &middle).expect("a group inside the range");
    let later = one_group(&tl, &after).expect("a group after the range");
    assert!(inside != g && later != g && inside != later);
    let speed = tl.clip(middle[0]).unwrap().speed;
    assert!(middle.iter().all(|id| tl.clip(*id).unwrap().speed == speed));
    assert_eq!(members(&tl, g), sorted(parts));
    tl.validate().unwrap();
}

#[test]
fn a_speed_range_on_chosen_tracks_leaves_the_members_on_the_other_tracks_out() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let g = one_group(&tl, &parts).unwrap();
    tl.speed_range(s(1.0), s(2.0), Speed::from_factor(2.0), None, Some(&[0, 1]))
        .unwrap();
    let uncut = one_group(&tl, &parts[2..]).expect("the uncut parts stay together");
    assert_ne!(uncut, g);
    assert_eq!(members(&tl, g), sorted(parts[..2].to_vec()));
    tl.validate().unwrap();
}

// ---------------------------------------------------------------- C.9 – C.11 stills

#[test]
fn the_freeze_stills_of_a_recording_form_one_group_and_a_magnetic_sound_leaves_the_halves() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let g = one_group(&tl, &parts).unwrap();
    tl.set_magnetic(1, true).unwrap();
    let stills = tl.freeze_frame(s(1.5), s(1.0)).unwrap();
    assert_eq!(stills.len(), 2);
    let frozen = one_group(&tl, &stills).expect("one group of stills");
    assert_ne!(frozen, g);
    assert_eq!(group(&tl, parts[1]), None, "the whole microphone left");
    assert_eq!(members(&tl, g), sorted(vec![parts[0], parts[2], parts[3]]));
    let rights = [at(&tl, 0, 2.5), at(&tl, 2, 2.5), at(&tl, 3, 2.5)];
    assert!(one_group(&tl, &rights).is_some());
    tl.validate().unwrap();
}

#[test]
fn holding_the_first_frame_of_both_pictures_groups_the_stills_and_the_last_frame_does_not() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let pictures = [parts[0], parts[3]];
    let mut first = tl.clone();
    let stills = first
        .hold_frames(&pictures, Edge::Start, s(0.5), RATE)
        .unwrap();
    assert_eq!(stills.len(), 2);
    assert!(one_group(&first, &stills).is_some());
    first.validate().unwrap();
    // The webcam ends a frame later: its still starts later than the screen's.
    let stills = tl.hold_frames(&pictures, Edge::End, s(0.5), RATE).unwrap();
    assert_eq!(stills.len(), 2);
    assert!(stills.iter().all(|id| group(&tl, *id).is_none()));
    tl.validate().unwrap();
}

#[test]
fn changing_the_length_of_a_freeze_keeps_its_stills_together() {
    let mut tl = Timeline::with_tracks(4);
    record(&mut tl, 1, 0.0, Some(FRAME));
    let stills = tl.freeze_frame(s(1.5), s(1.0)).unwrap();
    let frozen = one_group(&tl, &stills).unwrap();
    tl.set_still_length(stills[0], s(2.0)).unwrap();
    assert_eq!(members(&tl, frozen), sorted(stills.clone()));
    assert_eq!(spans(&tl, &stills), [(1.5, 3.5); 2]);
    tl.validate().unwrap();
}

// ---------------------------------------------------------------- C.12 insertion

#[test]
fn a_linked_clip_inserted_on_its_recordings_clock_joins_its_group() {
    let mut tl = Timeline::with_tracks(5);
    let parts = record(&mut tl, 1, 0.0, None);
    let g = one_group(&tl, &parts).unwrap();
    let link = tl.clip(parts[0]).unwrap().link;
    let camera = tl
        .insert_clip(
            3,
            Clip {
                link,
                ..part(101, Some(0), None, 0.0, 5.0)
            },
        )
        .unwrap();
    assert_eq!(group(&tl, camera), Some(g));
    // On another clock, or without the link, it joins nothing.
    let late = tl
        .insert_clip(
            4,
            Clip {
                link,
                ..part(102, Some(0), None, 1.0, 2.0)
            },
        )
        .unwrap();
    let plain = tl.insert_clip(4, part(1, Some(0), None, 3.0, 4.0)).unwrap();
    assert_eq!(group(&tl, late), None);
    assert_eq!(group(&tl, plain), None);
}

#[test]
fn an_inserted_clip_never_merges_two_groups() {
    let mut tl = Timeline::with_tracks(5);
    let parts = record(&mut tl, 1, 0.0, Some(0.0));
    let g = one_group(&tl, &parts).unwrap();
    // The microphone and the system audio left the halves together, on their clock.
    tl.tracks[1].locked = true;
    tl.tracks[2].locked = true;
    tl.split(&[parts[0]], s(2.0)).unwrap();
    tl.tracks[1].locked = false;
    tl.tracks[2].locked = false;
    let sounds = one_group(&tl, &parts[1..3]).unwrap();
    let link = tl.clip(parts[0]).unwrap().link;
    let extra = tl
        .insert_clip(
            4,
            Clip {
                link,
                ..part(105, Some(0), None, 0.0, 2.0)
            },
        )
        .unwrap();
    assert_eq!(
        group(&tl, extra),
        Some(g),
        "the first group in timeline order"
    );
    assert_eq!(members(&tl, sounds), sorted(parts[1..3].to_vec()));
}

#[test]
fn two_linked_clips_inserted_one_after_another_form_a_group() {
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
    assert_eq!(group(&tl, screen), None, "alone");
    let microphone = tl
        .insert_clip(
            1,
            Clip {
                link,
                ..part(1, None, Some(1), 0.0, 4.0)
            },
        )
        .unwrap();
    assert!(one_group(&tl, &[screen, microphone]).is_some());
}

#[test]
fn inserting_a_clip_without_a_link_hands_out_only_its_identifier() {
    let mut tl = Timeline::with_tracks(4);
    record(&mut tl, 1, 0.0, Some(FRAME));
    let before = tl.next_id;
    let id = tl.insert_clip(3, title(10.0, 1.0)).unwrap();
    assert_eq!((tl.next_id, id.0), (before + 1, before + 1));
}

// ---------------------------------------------------------------- C.13 paste

#[test]
fn copies_get_a_group_of_their_own_and_a_lone_copy_none() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let g = one_group(&tl, &parts).unwrap();
    let content = tl.copy_clips(&[parts[1]]);
    let copies = tl.paste(&content, s(10.0), 0).unwrap();
    let copied = one_group(&tl, &copies).expect("a group of the copies");
    assert_ne!(copied, g);
    assert_eq!(members(&tl, g), sorted(parts.clone()));
    // The microphone alone (the other tracks locked) is copied without a group.
    for track in [0, 2, 3] {
        tl.tracks[track].locked = true;
    }
    let content = tl.copy_clips(&[parts[1]]);
    assert_eq!(content.clips.len(), 1);
    let copy = tl.paste(&content, s(20.0), 1).unwrap();
    assert_eq!(group(&tl, copy[0]), None);
    tl.validate().unwrap();
}

#[test]
fn a_copied_range_of_a_locked_split_pastes_the_halves_as_one_group_and_the_sound_alone() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    tl.tracks[1].locked = true;
    tl.split(&[parts[0]], s(2.0)).unwrap();
    tl.tracks[1].locked = false;
    let content = tl.copy_range(Time::ZERO, s(2.0));
    assert_eq!(content.clips.len(), 4);
    let mut other = Timeline::with_tracks(4);
    let pasted = other.paste(&content, s(10.0), 0).unwrap();
    let microphone = at(&other, 1, 10.0);
    assert_eq!(group(&other, microphone), None);
    let halves: Vec<ClipId> = pasted.into_iter().filter(|id| *id != microphone).collect();
    assert_eq!(halves.len(), 3);
    assert!(one_group(&other, &halves).is_some());
    other.validate().unwrap();
}

#[test]
fn pasting_into_a_timeline_with_a_lower_counter_never_reuses_an_identifier() {
    let mut source = Timeline::with_tracks(4);
    for _ in 0..50 {
        source.new_clip_id();
    }
    let parts = record(&mut source, 1, 0.0, Some(FRAME));
    let content = source.copy_clips(&[parts[0]]);
    let mut tl = Timeline::with_tracks(4);
    let own = record(&mut tl, 2, 0.0, None);
    let first = tl.paste(&content, s(10.0), 0).unwrap();
    let second = tl.paste(&content, s(20.0), 0).unwrap();
    let groups = [
        one_group(&tl, &own).unwrap(),
        one_group(&tl, &first).unwrap(),
        one_group(&tl, &second).unwrap(),
    ];
    assert!(groups[0] != groups[1] && groups[1] != groups[2] && groups[0] != groups[2]);
    let used: Vec<u64> = tl
        .tracks
        .iter()
        .map(|track| track.id.0)
        .chain(tl.all_clip_ids().iter().map(|id| id.0))
        .collect();
    assert!(
        groups
            .iter()
            .all(|g| !used.contains(&g.0) && g.0 <= tl.next_id)
    );
    tl.validate().unwrap();
}

#[test]
fn ungrouping_into_a_timeline_whose_counter_was_stripped_reuses_no_group() {
    let mut source = Timeline::with_tracks(4);
    let parts = record(&mut source, 1, 0.0, Some(FRAME));
    let wrapper = source.group_clips(&parts).unwrap();
    let content = source.copy_clips(&[wrapper]);
    let mut tl = Timeline::with_tracks(5);
    let own = record(&mut tl, 2, 0.0, None);
    let g = one_group(&tl, &own).unwrap();
    tl.next_id = 0;
    let pasted = tl.paste(&content, s(10.0), 4).unwrap();
    let flattened = tl.ungroup_clip(pasted[0]).unwrap();
    assert_eq!(flattened.len(), 4);
    let copied = one_group(&tl, &flattened).expect("one group");
    assert_ne!(copied, g);
    assert_eq!(members(&tl, g), sorted(own));
    let ids: Vec<u64> = tl.all_clip_ids().iter().map(|id| id.0).collect();
    assert!(!ids.contains(&copied.0));
    tl.validate().unwrap();
}

// ---------------------------------------------------------------- C.14 detach

#[test]
fn a_sound_detached_from_a_recording_part_joins_its_group() {
    let mut tl = Timeline::with_tracks(3);
    let link = Some(tl.new_link_id());
    let screen = tl
        .insert_clip(
            0,
            Clip {
                link,
                ..part(1, Some(0), Some(2), 0.0, 4.0)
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
    let g = one_group(&tl, &[screen, microphone]).unwrap();
    let sound = tl.detach_audio(screen).unwrap();
    assert_eq!(group(&tl, sound), Some(g));
    tl.validate().unwrap();
}

#[test]
fn a_sound_detached_from_a_linked_clip_alone_pairs_with_it() {
    let mut tl = Timeline::with_tracks(2);
    let link = Some(tl.new_link_id());
    let screen = tl
        .insert_clip(
            0,
            Clip {
                link,
                ..part(1, Some(0), Some(2), 0.0, 4.0)
            },
        )
        .unwrap();
    assert_eq!(group(&tl, screen), None);
    let sound = tl.detach_audio(screen).unwrap();
    assert!(one_group(&tl, &[screen, sound]).is_some());
    assert_eq!(tl.edit_group_ids(&[sound]).len(), 2);
}

#[test]
fn a_sound_detached_from_a_clip_without_a_link_is_only_a_speed_partner() {
    let mut tl = Timeline::with_tracks(2);
    let video = tl
        .insert_clip(0, part(1, Some(0), Some(1), 0.0, 4.0))
        .unwrap();
    let sound = tl.detach_audio(video).unwrap();
    assert_eq!(group(&tl, sound), None);
    assert_eq!(group(&tl, video), None);
    assert_eq!(tl.edit_group_ids(&[sound]), [sound]);
    assert_eq!(tl.linked_partners(&[video]), [sound]);
}

// ---------------------------------------------------------------- C.16 Link

#[test]
fn linking_a_part_keeps_its_group() {
    let mut tl = Timeline::with_tracks(5);
    let parts = record(&mut tl, 1, 0.0, Some(0.0));
    let g = one_group(&tl, &parts).unwrap();
    let t = tl.insert_clip(4, title(0.0, 4.0)).unwrap();
    tl.link_clips(&[parts[0], t]).unwrap();
    assert_eq!(members(&tl, g), sorted(parts));
    assert_eq!(group(&tl, t), None);
}

#[test]
fn a_recording_with_a_linked_part_trims_every_part_by_one_delta() {
    let mut tl = Timeline::with_tracks(5);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let t = tl.insert_clip(4, title(0.0, 4.0)).unwrap();
    tl.link_clips(&[parts[0], t]).unwrap();
    assert_eq!(tl.trim_end(parts[1], s(3.0)), Ok(s(3.0)));
    assert_eq!(spans(&tl, &parts[..3]), [(0.0, 3.0); 3]);
    assert_eq!(spans(&tl, &parts[3..]), [(0.0, 3.0 + FRAME)]);
    assert_eq!(spans(&tl, &[t]), [(0.0, 3.0)]);
    // Past the end of the screen's media: refused, also as an edge drag of the webcam.
    let before = tl.clone();
    assert_eq!(
        tl.trim_end(parts[1], s(4.5)),
        Err(EditError::SourceTooShort)
    );
    assert_eq!(tl, before);
    let dragged = tl.extend_edge(parts[3], Edge::End, s(5.0), RATE);
    assert_eq!(dragged, Err(EditError::SourceTooShort));
    assert_eq!(tl, before);
}

// ---------------------------------------------------------------- C.17 Unlink

#[test]
fn unlink_takes_every_clip_of_the_edit_link_set_out_and_a_lone_remainder_loses_its_group() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, None);
    tl.link_clips(&[parts[0], parts[1]]).unwrap();
    tl.unlink_clips(&[parts[0]]).unwrap();
    assert!(parts.iter().all(|id| group(&tl, *id).is_none()));
    // Refused with a locked partner, as before.
    let mut tl = Timeline::with_tracks(5);
    let parts = record(&mut tl, 1, 0.0, None);
    let t = tl.insert_clip(4, title(0.0, 4.0)).unwrap();
    tl.link_clips(&[parts[0], t]).unwrap();
    tl.tracks[4].locked = true;
    let before = tl.clone();
    assert_eq!(tl.unlink_clips(&[parts[0]]), Err(EditError::Locked));
    assert_eq!(tl, before);
}

// ---------------------------------------------------------------- C.18 Group / Ungroup

#[test]
fn grouping_a_recording_keeps_its_group_inside() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let g = one_group(&tl, &parts).unwrap();
    let wrapper = tl.group_clips(&parts).unwrap();
    let inner = tl.at_path(&[wrapper]).unwrap();
    assert_eq!(members(inner, g), sorted(parts));
    assert_eq!(group(&tl, wrapper), None);
    tl.validate().unwrap();
}

#[test]
fn grouping_part_of_a_sync_group_is_refused_also_with_the_missing_member_locked() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let refused = |tl: &Timeline| {
        matches!(
            tl.clone().group_clips(&parts[..3]),
            Err(EditError::UnsupportedGroup(_))
        )
    };
    assert!(refused(&tl));
    tl.tracks[3].locked = true;
    assert!(refused(&tl));
}

#[test]
fn ungrouping_gives_fresh_groups_and_a_trimmed_window_drops_a_lone_member() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(-2.0));
    let g = one_group(&tl, &parts).unwrap();
    let mut whole = tl.clone();
    let wrapper = whole.group_clips(&parts).unwrap();
    let flattened = whole.ungroup_clip(wrapper).unwrap();
    let fresh = one_group(&whole, &flattened).expect("one group");
    assert_ne!(fresh, g);
    whole.validate().unwrap();
    // Only the screen and a webcam of 2 s inside; the window keeps 3 s to 4 s.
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
    let camera = tl
        .insert_clip(
            1,
            Clip {
                link,
                ..part(2, Some(0), None, 0.0, 2.0)
            },
        )
        .unwrap();
    assert!(one_group(&tl, &[screen, camera]).is_some());
    let wrapper = tl.group_clips(&[screen, camera]).unwrap();
    tl.trim_start(wrapper, s(3.0)).unwrap();
    let flattened = tl.ungroup_clip(wrapper).unwrap();
    assert_eq!(flattened.len(), 1);
    assert_eq!(group(&tl, flattened[0]), None);
    tl.validate().unwrap();
}

// ---------------------------------------------------------------- C.19 locks

#[test]
fn locking_and_unlocking_change_no_group() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let before = tl.clone();
    tl.tracks[1].locked = true;
    assert_eq!(tl.edit_group_ids(&[parts[0]]).len(), 3);
    assert_eq!(tl.edit_group_ids(&[parts[1]]), [parts[1]]);
    tl.tracks[1].locked = false;
    assert_eq!(tl, before);
}

#[test]
fn packing_leaves_a_locked_member_behind_out() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 1.0, Some(FRAME));
    let g = one_group(&tl, &parts).unwrap();
    tl.tracks[1].locked = true;
    tl.set_magnetic(0, true).unwrap();
    assert_eq!(
        spans(&tl, &[parts[0], parts[2], parts[1]]),
        [(0.0, 4.0), (0.0, 4.0), (1.0, 5.0)]
    );
    assert_eq!(group(&tl, parts[1]), None);
    assert_eq!(members(&tl, g), sorted(vec![parts[0], parts[2], parts[3]]));
}

// ---------------------------------------------------------------- D settle

#[test]
fn the_larger_part_keeps_the_group_ties_go_by_timeline_order_and_leavers_stay_together() {
    // Three move, the locked webcam stays: it leaves alone.
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let g = one_group(&tl, &parts).unwrap();
    tl.tracks[3].locked = true;
    tl.move_clips(&[parts[1]], s(5.0), 0).unwrap();
    assert_eq!(members(&tl, g), sorted(parts[..3].to_vec()));
    assert_eq!(group(&tl, parts[3]), None);
    // Two and two: the part with the lowest track keeps the group, the others share one.
    for locked in [[1, 2], [0, 1]] {
        let mut tl = Timeline::with_tracks(4);
        let parts = record(&mut tl, 1, 0.0, Some(FRAME));
        let g = one_group(&tl, &parts).unwrap();
        for track in locked {
            tl.tracks[track].locked = true;
        }
        let moved = if locked[0] == 0 { parts[2] } else { parts[0] };
        tl.move_clips(&[moved], s(5.0), 0).unwrap();
        let (kept, left) = if locked[0] == 0 {
            ([parts[0], parts[1]], [parts[2], parts[3]])
        } else {
            ([parts[0], parts[3]], [parts[1], parts[2]])
        };
        assert_eq!(members(&tl, g), sorted(kept.to_vec()), "locked {locked:?}");
        let other = one_group(&tl, &left).expect("a group of their own");
        assert_ne!(other, g);
    }
}

#[test]
fn the_same_edit_gives_the_same_groups() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    tl.tracks[1].locked = true;
    let (mut a, mut b) = (tl.clone(), tl.clone());
    a.split(&[parts[0]], s(2.0)).unwrap();
    b.split(&[parts[0]], s(2.0)).unwrap();
    assert_eq!(a, b);
}

#[test]
fn a_move_that_changes_nothing_leaves_the_counter_alone() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let before = tl.clone();
    tl.move_clips(&[parts[0]], Time::ZERO, 0).unwrap();
    assert_eq!(tl, before);
}

#[test]
fn one_undo_restores_the_groups_before_an_edit() {
    let mut project = Project::default();
    let parts = record(&mut project.timeline, 1, 0.0, Some(FRAME));
    project.timeline.tracks[1].locked = true;
    let before = project.clone();
    let mut editor = Editor::new(project);
    editor
        .apply("Split", |p| p.timeline.split(&[parts[0]], s(2.0)))
        .unwrap();
    assert_eq!(
        editor.project().timeline.clip(parts[1]).unwrap().sync_group,
        None
    );
    assert!(editor.undo());
    assert_eq!(editor.project(), &before);
}

// ---------------------------------------------------------------- B.3 validation

#[test]
fn a_group_on_two_clocks_does_not_validate() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let r = tl.find(parts[2]).unwrap();
    tl.tracks[r.track].clips[r.index].start = s(1.0);
    let error = tl.validate().unwrap_err();
    assert!(error.contains("sync group"), "{error}");
    assert!(!error.contains("nesting"), "{error}");
}
