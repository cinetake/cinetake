//! Files of version 8 and older get the sync groups their links gave them, once.

use super::*;
use crate::{MediaId, Project, Speed};

/// A file the build before saved sync groups wrote, with the groups it showed for
/// every part.
const FIXTURE: &str = include_str!("../../testdata/recordings_v8.json");

fn s(seconds: f64) -> Time {
    Time::from_seconds(seconds)
}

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

/// The clip on `track` starting at `start` seconds.
fn at(tl: &Timeline, track: usize, start: f64) -> ClipId {
    tl.tracks[track]
        .clips
        .iter()
        .find(|clip| clip.start == s(start))
        .unwrap_or_else(|| panic!("no clip at {start} on track {track}"))
        .id
}

fn group(tl: &Timeline, id: ClipId) -> Option<SyncGroupId> {
    tl.clip(id).unwrap().sync_group
}

/// The sets of clips sharing a sync group, each sorted, in the order of their ids.
fn groups(tl: &Timeline) -> Vec<Vec<ClipId>> {
    let mut by_group: std::collections::BTreeMap<SyncGroupId, Vec<ClipId>> = Default::default();
    for clip in tl.tracks.iter().flat_map(|track| &track.clips) {
        if let Some(g) = clip.sync_group {
            by_group.entry(g).or_default().push(clip.id);
        }
    }
    let mut sets: Vec<Vec<ClipId>> = by_group
        .into_values()
        .map(|mut ids| {
            ids.sort();
            ids
        })
        .collect();
    sets.sort();
    sets
}

fn sorted(mut ids: Vec<ClipId>) -> Vec<ClipId> {
    ids.sort();
    ids
}

fn load(json: &str) -> Project {
    Project::from_json(json, None).unwrap()
}

/// `tl` saved as a file of version 8 and loaded again.
fn old_file(tl: Timeline) -> Timeline {
    let mut project = Project::default();
    project.timeline = tl;
    let mut value: serde_json::Value =
        serde_json::from_str(&project.to_json(None).unwrap()).unwrap();
    value["version"] = 8.into();
    load(&value.to_string()).timeline
}

#[test]
fn version_8_files_get_the_groups_their_links_gave_them() {
    assert!(FIXTURE.contains("\"version\": 8,"));
    let mut tl = load(FIXTURE).timeline;
    let ids = |pairs: &[(usize, f64)]| -> Vec<ClipId> {
        sorted(
            pairs
                .iter()
                .map(|(track, start)| at(&tl, *track, *start))
                .collect(),
        )
    };
    // (a) the placed recording and (f) its copy stacked on it, never merged; (b) the
    // sound and webcam of a screen cut alone, each half alone; (c) a tail trimmed alone;
    // (d) a part on a locked track; (e) the screen and webcam, the edit-linked microphone
    // and the unlinked system audio out.
    let mut expected = vec![
        ids(&[(1, 0.0), (2, 0.0), (3, 0.0), (4, 0.0)]),
        ids(&[(5, 0.0), (6, 0.0), (7, 0.0), (8, 0.0)]),
        ids(&[(2, 10.0), (4, 10.0)]),
        ids(&[(1, 20.0), (2, 20.0)]),
        ids(&[(1, 30.0), (9, 30.0)]),
        ids(&[(1, 40.0), (4, 40.0)]),
    ];
    expected.sort();
    assert_eq!(groups(&tl), expected);
    for (track, start) in [(1, 10.0), (1, 12.0), (2, 40.0), (3, 40.0), (5, 40.0)] {
        assert_eq!(group(&tl, at(&tl, track, start)), None, "{track} {start}");
    }
    // (d) while its track is locked, and after unlocking.
    let screen = at(&tl, 1, 30.0);
    assert!(tl.tracks[9].locked);
    assert_eq!(tl.edit_group_ids(&[screen]), [screen]);
    tl.tracks[9].locked = false;
    assert_eq!(tl.edit_group_ids(&[screen]).len(), 2);
    // (h) a video and its sound placed apart: no group, still speed partners.
    let (video, sound) = (at(&tl, 1, 60.0), at(&tl, 2, 60.0));
    assert_eq!((group(&tl, video), group(&tl, sound)), (None, None));
    assert_eq!(tl.linked_partners(&[video]), [sound]);
    assert_eq!(tl.edit_group_ids(&[video]), [video]);
    // (g) the recording inside a Group clip.
    let wrapper = at(&tl, 0, 50.0);
    let inner = tl.at_path(&[wrapper]).unwrap();
    assert_eq!(groups(inner), [sorted(inner.all_clip_ids())]);
    assert_eq!(inner.all_clip_ids().len(), 2);
    tl.validate().unwrap();
}

#[test]
fn migrated_files_save_as_version_9_and_never_migrate_again() {
    let project = load(FIXTURE);
    let json = project.to_json(None).unwrap();
    assert!(json.contains("\"version\": 9,"));
    assert!(json.contains("\"sync_group\""));
    let again = load(&json);
    assert_eq!(again, project);
    assert_eq!(again.to_json(None).unwrap(), json);
    // Edits after loading decide membership: a split with (d)'s locked microphone
    // leaves it out, also after unlocking, saving and loading.
    let mut tl = again.timeline;
    let (screen, microphone) = (at(&tl, 1, 30.0), at(&tl, 9, 30.0));
    tl.split(&[screen], s(32.0)).unwrap();
    tl.tracks[9].locked = false;
    assert_eq!(tl.edit_group_ids(&[microphone]), [microphone]);
    assert_eq!(tl.edit_group_ids(&[screen]), [screen]);
    let mut project = Project::default();
    project.timeline = tl;
    let reloaded = load(&project.to_json(None).unwrap()).timeline;
    assert_eq!(reloaded.edit_group_ids(&[microphone]), [microphone]);
    assert_eq!(reloaded, project.timeline);
}

#[test]
fn migrated_groups_reuse_no_other_identifier() {
    let tl = load(FIXTURE).timeline;
    fn check(tl: &Timeline) {
        let mut used: Vec<u64> = tl.tracks.iter().map(|track| track.id.0).collect();
        used.extend(tl.markers.iter().map(|marker| marker.id.0));
        let mut groups = Vec::new();
        for clip in tl.tracks.iter().flat_map(|track| &track.clips) {
            used.push(clip.id.0);
            used.extend(clip.link.map(|l| l.0));
            used.extend(clip.edit_link.map(|l| l.0));
            groups.extend(clip.sync_group.map(|g| g.0));
            if let ClipSource::Group(group) = &clip.source {
                check(&group.timeline);
            }
        }
        for g in groups {
            assert!(!used.contains(&g), "{g} is used");
            assert!(g <= tl.next_id, "{g} above the counter {}", tl.next_id);
        }
    }
    check(&tl);
}

#[test]
fn version_1_files_migrate_too() {
    let mut tl = Timeline::with_tracks(2);
    let link = Some(tl.new_link_id());
    for (track, clip) in [
        (0, part(1, Some(0), None, 0.0, 4.0)),
        (1, part(1, None, Some(1), 0.0, 4.0)),
    ] {
        let mut clip = Clip { link, ..clip };
        clip.id = tl.new_clip_id();
        tl.tracks[track].clips.push(clip);
    }
    let mut project = Project::default();
    project.timeline = tl;
    let mut value: serde_json::Value =
        serde_json::from_str(&project.to_json(None).unwrap()).unwrap();
    value["version"] = 1.into();
    value["timeline"].as_object_mut().unwrap().remove("next_id");
    let tl = load(&value.to_string()).timeline;
    let ids = tl.all_clip_ids();
    assert_eq!(groups(&tl), [sorted(ids.clone())]);
    assert_eq!(sorted(tl.edit_group_ids(&[ids[0]])), sorted(ids));
}

/// The parts of a recording as an old file holds them: (track, clip) pushed directly.
fn old_recording(clips: Vec<(usize, Clip)>, tracks: usize) -> (Timeline, Vec<ClipId>) {
    let mut tl = Timeline::with_tracks(tracks);
    let link = Some(tl.new_link_id());
    let mut ids = Vec::new();
    for (track, clip) in clips {
        let mut clip = Clip { link, ..clip };
        clip.id = tl.new_clip_id();
        ids.push(clip.id);
        tl.tracks[track].clips.push(clip);
        tl.tracks[track].clips.sort_by_key(|c| c.start);
    }
    (old_file(tl), ids)
}

#[test]
fn old_projects_with_a_screen_cut_alone_keep_their_sound_and_webcam() {
    // Before parts were cut together, a recording was the screen with its system audio,
    // the microphone of the same file and the webcam; a click and Split cut the screen.
    let mut right = part(1, Some(0), Some(2), 2.0, 2.0);
    right.source_in = s(2.0);
    right.source_len = Some(s(4.0));
    let mut left = part(1, Some(0), Some(2), 0.0, 4.0);
    left.duration = s(2.0);
    let (mut tl, ids) = old_recording(
        vec![
            (0, left),
            (1, part(1, None, Some(1), 0.0, 4.0)),
            (2, part(2, Some(0), None, 0.0, 4.0)),
            (0, right),
        ],
        3,
    );
    let [screen, microphone, camera, right] = [ids[0], ids[1], ids[2], ids[3]];
    assert_eq!(tl.edit_group_ids(&[screen]), [screen]);
    assert_eq!(tl.edit_group_ids(&[right]), [right]);
    assert_eq!(tl.edit_group_ids(&[camera]), [camera, microphone]);
    let mut trimmed = tl.clone();
    trimmed.trim_end(screen, s(1.0)).unwrap();
    let spans: Vec<(Time, Time)> = [microphone, camera]
        .iter()
        .map(|id| {
            let clip = trimmed.clip(*id).unwrap();
            (clip.start, clip.end())
        })
        .collect();
    assert_eq!(spans, [(Time::ZERO, s(4.0)); 2]);
    tl.delete_clips(&[screen]).unwrap();
    assert!(tl.clip(microphone).is_some() && tl.clip(camera).is_some());
}

#[test]
fn old_projects_with_a_tail_trimmed_part_change_speed_with_their_recording() {
    // Older builds trimmed one clip: the screen with its system audio ends at 3 s, the
    // microphone of the same file still at 4 s.
    for webcam in [false, true] {
        let mut screen = part(1, Some(0), Some(2), 0.0, 4.0);
        screen.duration = s(3.0);
        let mut clips = vec![(0, screen), (1, part(1, None, Some(1), 0.0, 4.0))];
        if webcam {
            clips.push((2, part(2, Some(0), None, 0.0, 4.0)));
        }
        let (mut tl, ids) = old_recording(clips, 3);
        let partners = tl.linked_partners(&[ids[0]]);
        assert_eq!(partners, ids[1..], "webcam {webcam}");
        let all = [vec![ids[0]], partners].concat();
        tl.set_speed(&all, Speed::from_factor(2.0), None).unwrap();
        let at = |id: ClipId| tl.clip(id).unwrap().source_time(s(1.0));
        assert_eq!(at(ids[1]), at(ids[0]), "webcam {webcam}");
    }
}

#[test]
fn old_projects_with_half_of_a_cut_part_never_retime_its_uncut_sound() {
    // The screen cut at 2 s alone, its microphone whole.
    let mut right = part(1, Some(0), None, 2.0, 2.0);
    right.source_in = s(2.0);
    right.source_len = Some(s(4.0));
    let mut left = part(1, Some(0), None, 0.0, 4.0);
    left.duration = s(2.0);
    let (mut tl, ids) = old_recording(
        vec![(0, left), (0, right), (1, part(1, None, Some(1), 0.0, 4.0))],
        2,
    );
    let [left, right, microphone] = [ids[0], ids[1], ids[2]];
    assert!(tl.linked_partners(&[left]).is_empty());
    assert!(tl.linked_partners(&[right]).is_empty());
    assert!(tl.linked_partners(&[microphone]).is_empty());
    tl.set_speed(&[left], Speed::from_factor(1.25), None)
        .unwrap();
    assert_eq!(tl.clip(microphone).unwrap().speed, Speed::NORMAL);
}
