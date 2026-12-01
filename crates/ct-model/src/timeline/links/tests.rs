use super::*;
use crate::{Editor, MediaId, Project, Speed};

fn secs(n: f64) -> Time {
    Time::from_seconds(n)
}
fn fixture() -> (Timeline, ClipId, ClipId) {
    let mut tl = Timeline::with_tracks(3);
    let mut make = |track, start, source_in| {
        tl.insert_clip(
            track,
            Clip::new(
                secs(start),
                secs(4.0),
                ClipSource::Media {
                    media: MediaId(1),
                    video_stream: Some(0),
                    audio_stream: None,
                },
                secs(source_in),
                Some(secs(20.0)),
            ),
        )
        .unwrap()
    };
    let a = make(0, 1.0, 2.0);
    let b = make(1, 2.0, 3.0);
    (tl, a, b)
}

#[test]
fn explicit_links_move_delete_and_copy_as_one_selection_with_relative_offsets() {
    let (mut tl, a, b) = fixture();
    tl.link_clips(&[a, b]).unwrap();
    assert_eq!(tl.edit_linked_ids(&[a]), vec![a, b]);
    assert_eq!(tl.copy_clips(&[a]).clips.len(), 2);
    tl.move_clips(&[a], secs(3.0), 0).unwrap();
    assert_eq!(tl.clip(a).unwrap().start, secs(4.0));
    assert_eq!(tl.clip(b).unwrap().start, secs(5.0));
    assert_eq!(tl.clip(a).unwrap().source_in, secs(2.0));
    assert_eq!(tl.delete_clips(&[b]).unwrap().len(), 2);
}

#[test]
fn linked_trim_uses_one_delta_and_rejects_any_source_limit_atomically() {
    let (mut tl, a, b) = fixture();
    tl.link_clips(&[a, b]).unwrap();
    tl.trim_start(a, secs(2.0)).unwrap();
    assert_eq!(tl.clip(a).unwrap().source_in, secs(3.0));
    assert_eq!(tl.clip(b).unwrap().source_in, secs(4.0));
    assert_eq!(tl.clip(b).unwrap().start, secs(3.0));
    assert_eq!(tl.clip(b).unwrap().duration, secs(3.0));
    tl.trim_end(a, secs(4.0)).unwrap();
    assert_eq!(tl.clip(b).unwrap().end(), secs(5.0));
    let before = tl.clone();
    assert!(tl.trim_start(a, secs(-10.0)).is_err());
    assert_eq!(tl, before);
}

#[test]
fn locked_linked_partner_blocks_commands_without_partial_changes() {
    let (mut tl, a, b) = fixture();
    tl.link_clips(&[a, b]).unwrap();
    tl.tracks[1].locked = true;
    let before = tl.clone();
    assert_eq!(tl.move_clips(&[a], secs(1.0), 0), Err(EditError::Locked));
    assert_eq!(tl.trim_end(a, secs(4.0)), Err(EditError::Locked));
    assert_eq!(tl.delete_clips(&[a]), Err(EditError::Locked));
    assert_eq!(tl.ripple_delete_clips(&[a]), Err(EditError::Locked));
    assert_eq!(tl.split(&[a], secs(3.0)), Err(EditError::Locked));
    assert_eq!(tl.unlink_clips(&[a]), Err(EditError::Locked));
    assert_eq!(tl, before);
}

#[test]
fn split_sides_and_pasted_instances_get_separate_edit_links() {
    let (mut tl, a, b) = fixture();
    let original = tl.link_clips(&[a, b]).unwrap();
    let rights = tl.split(&[a], secs(3.0)).unwrap();
    assert_eq!(rights.len(), 2);
    assert_eq!(tl.edit_linked_ids(&[a]), vec![a, b]);
    let right_link = tl.clip(rights[0]).unwrap().edit_link.unwrap();
    assert_ne!(right_link, original);
    assert!(
        rights
            .iter()
            .all(|id| tl.clip(*id).unwrap().edit_link == Some(right_link))
    );
    let copied = tl.copy_clips(&[rights[0]]);
    let pasted = tl.paste(&copied, secs(10.0), 0).unwrap();
    assert_eq!(pasted.len(), 2);
    let copy_link = tl.clip(pasted[0]).unwrap().edit_link.unwrap();
    assert_ne!(copy_link, right_link);
    assert!(
        pasted
            .iter()
            .all(|id| tl.clip(*id).unwrap().edit_link == Some(copy_link))
    );
}

#[test]
fn unlink_disables_implicit_same_media_and_recording_speed_partners() {
    let (mut tl, a, b) = fixture();
    tl.clip_mut(b).unwrap().start = secs(1.0);
    tl.clip_mut(b).unwrap().source_in = secs(2.0);
    let recording = tl.new_link_id();
    let group = Some(tl.new_sync_group_id());
    for id in [a, b] {
        let clip = tl.clip_mut(id).unwrap();
        clip.link = Some(recording);
        clip.sync_group = group;
    }
    assert_eq!(tl.linked_partners(&[a]), vec![b]);
    tl.unlink_clips(&[a]).unwrap();
    assert!(tl.linked_partners(&[a]).is_empty());
    assert!(tl.linked_partners(&[b]).is_empty());
    tl.set_speed(&[a], Speed::from_factor(2.0), None).unwrap();
    assert_eq!(tl.clip(b).unwrap().speed, Speed::NORMAL);
    tl.link_clips(&[a, b]).unwrap();
    assert!(!tl.clip(a).unwrap().auto_sync_disabled);
}

#[test]
fn explicit_links_have_optional_versioning_and_global_undo() {
    let (timeline, a, b) = fixture();
    let mut project = Project::default();
    project.timeline = timeline;
    let mut editor = Editor::new(project.clone());
    editor
        .apply("Link", |p| p.timeline.link_clips(&[a, b]))
        .unwrap();
    assert_eq!(editor.project().required_version(), 7);
    assert!(editor.undo());
    assert_eq!(editor.project(), &project);
    assert_eq!(editor.project().required_version(), 1);
    assert!(
        !editor
            .project()
            .to_json(None)
            .unwrap()
            .contains("edit_link")
    );
    assert!(editor.redo());
    let linked = editor.project().clone();
    assert_eq!(
        Project::from_json(&linked.to_json(None).unwrap(), None).unwrap(),
        linked
    );
}

#[test]
fn group_boundaries_and_recursive_remapping_preserve_edit_link_families() {
    let (mut tl, a, b) = fixture();
    let link = tl.link_clips(&[a, b]).unwrap();
    assert!(tl.group_clips(&[a]).is_err());
    let group = tl.group_clips(&[a, b]).unwrap();
    let ClipSource::Group(group) = &mut tl.clip_mut(group).unwrap().source else {
        panic!("group")
    };
    group.timeline.remap_ids();
    let ids = group.timeline.all_clip_ids();
    let remapped = group.timeline.clip(ids[0]).unwrap().edit_link.unwrap();
    assert_ne!(remapped, link);
    assert!(
        ids.iter()
            .all(|id| group.timeline.clip(*id).unwrap().edit_link == Some(remapped))
    );
}

#[test]
fn magnetic_move_cannot_silently_destroy_link_offsets() {
    let (mut tl, a, b) = fixture();
    tl.link_clips(&[a, b]).unwrap();
    tl.tracks[1].magnetic = true;
    let before = tl.clone();
    assert!(tl.move_clips(&[a], secs(2.0), 0).is_err());
    assert_eq!(tl, before);
}

#[test]
fn range_operations_split_families_and_reject_locked_or_excluded_partners() {
    let (mut tl, a, b) = fixture();
    tl.link_clips(&[a, b]).unwrap();
    let before = tl.clone();
    assert!(
        tl.speed_range(
            secs(2.5),
            secs(3.5),
            Speed::from_factor(2.0),
            None,
            Some(&[0])
        )
        .is_err()
    );
    assert_eq!(tl, before);
    tl.tracks[1].locked = true;
    let locked = tl.clone();
    assert_eq!(
        tl.delete_range(secs(2.5), secs(3.5), None, true),
        Err(EditError::Locked)
    );
    assert_eq!(tl, locked);
    tl.tracks[1].locked = false;
    tl.speed_range(secs(2.5), secs(3.5), Speed::from_factor(2.0), None, None)
        .unwrap();
    let left = tl.clip(a).unwrap().edit_link;
    let middle = tl.tracks[0].clip_at(secs(2.7)).unwrap().edit_link;
    let right = tl.tracks[0].clip_at(secs(3.2)).unwrap().edit_link;
    assert!(left.is_some() && middle.is_some() && right.is_some());
    assert_ne!(left, middle);
    assert_ne!(middle, right);
    assert_ne!(left, right);
    assert_eq!(
        tl.tracks[0].clip_at(secs(2.7)).unwrap().source_in,
        secs(3.5)
    );
}

#[test]
fn freeze_and_hold_have_independent_still_links_and_preserve_source_clocks() {
    let (mut tl, a, b) = fixture();
    tl.clip_mut(b).unwrap().start = secs(1.0);
    tl.clip_mut(b).unwrap().source_in = secs(2.0);
    let link = tl.link_clips(&[a, b]).unwrap();
    let stills = tl.freeze_frame(secs(3.0), secs(1.0)).unwrap();
    assert_eq!(stills.len(), 2);
    let still_link = tl.clip(stills[0]).unwrap().edit_link;
    assert_ne!(still_link, Some(link));
    assert_eq!(tl.clip(stills[1]).unwrap().edit_link, still_link);
    for id in stills {
        assert_eq!(tl.clip(id).unwrap().source_in, secs(4.0));
    }
    assert_ne!(
        tl.tracks[0].clip_at(secs(4.1)).unwrap().edit_link,
        Some(link)
    );
    assert_eq!(
        tl.tracks[0].clip_at(secs(4.1)).unwrap().source_in,
        secs(4.0)
    );
    let holds = tl
        .hold_frames(&[a], Edge::Start, secs(0.5), FrameRate::FPS_30)
        .unwrap();
    assert_eq!(holds.len(), 2);
    assert_ne!(tl.clip(holds[0]).unwrap().edit_link, Some(link));
    assert_eq!(
        tl.clip(holds[0]).unwrap().edit_link,
        tl.clip(holds[1]).unwrap().edit_link
    );
    assert_eq!(tl.clip(a).unwrap().source_in, secs(2.0));
}

#[test]
fn explicit_numeric_speed_keeps_offsets_and_locked_partner_is_not_silently_skipped() {
    let (mut tl, a, b) = fixture();
    tl.link_clips(&[a, b]).unwrap();
    tl.set_speed(&[a], Speed::from_factor(2.0), None).unwrap();
    for id in [a, b] {
        assert_eq!(tl.clip(id).unwrap().duration, secs(2.0));
    }
    assert_eq!(tl.clip(a).unwrap().source_in, secs(2.0));
    assert_eq!(tl.clip(b).unwrap().source_in, secs(3.0));
    assert_eq!(
        tl.clip(b).unwrap().start - tl.clip(a).unwrap().start,
        secs(1.0)
    );
    tl.tracks[1].locked = true;
    let before = tl.clone();
    assert_eq!(
        tl.set_speed(&[a], Speed::NORMAL, None),
        Err(EditError::Locked)
    );
    assert_eq!(tl, before);
}

#[test]
fn magnetic_paste_rejects_copied_link_drift_atomically() {
    let mut tl = Timeline::with_tracks(2);
    let mut ids = Vec::new();
    for (track, duration) in [(0, 2.0), (1, 5.0)] {
        ids.push(
            tl.insert_clip(
                track,
                Clip::new(
                    Time::ZERO,
                    secs(duration),
                    ClipSource::Color([255; 4]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap(),
        );
        tl.tracks[track].magnetic = true;
    }
    tl.link_clips(&ids).unwrap();
    let content = tl.copy_clips(&[ids[0]]);
    let before = tl.clone();
    assert_eq!(tl.paste(&content, secs(5.0), 0), Err(EditError::Overlap));
    assert_eq!(
        tl, before,
        "failed paste leaves clips, links and id allocation untouched"
    );
    let neutral = tl.tracks.len();
    tl.add_track(neutral);
    tl.add_track(neutral + 1);
    let pasted = tl.paste(&content, secs(5.0), neutral).unwrap();
    assert!(
        pasted
            .iter()
            .all(|id| tl.clip(*id).unwrap().start == secs(5.0))
    );
    assert_eq!(
        tl.clip(pasted[0]).unwrap().edit_link,
        tl.clip(pasted[1]).unwrap().edit_link
    );
    assert_ne!(
        tl.clip(pasted[0]).unwrap().edit_link,
        tl.clip(ids[0]).unwrap().edit_link
    );
}

#[test]
fn even_unlinked_paste_cannot_displace_only_one_existing_link_partner() {
    let mut tl = Timeline::with_tracks(2);
    let mut ids = Vec::new();
    for track in [0, 1] {
        ids.push(
            tl.insert_clip(
                track,
                Clip::new(
                    Time::ZERO,
                    secs(3.0),
                    ClipSource::Color([255; 4]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap(),
        );
        tl.tracks[track].magnetic = true;
    }
    tl.link_clips(&ids).unwrap();
    let content = ClipboardContent {
        clips: vec![(
            0,
            Clip::new(
                Time::ZERO,
                secs(1.0),
                ClipSource::Color([0; 4]),
                Time::ZERO,
                None,
            ),
        )],
        duration: secs(1.0),
        ..Default::default()
    };
    let before = tl.clone();
    assert_eq!(tl.paste(&content, Time::ZERO, 0), Err(EditError::Overlap));
    assert_eq!(tl, before);
}

#[test]
fn unrelated_split_and_range_edits_do_not_reassign_existing_link_families() {
    for operation in 0..3 {
        let (mut tl, a, b) = fixture();
        tl.clip_mut(b).unwrap().start = secs(8.0);
        let link = tl.link_clips(&[a, b]).unwrap();
        let other = tl
            .insert_clip(
                2,
                Clip::new(
                    secs(4.0),
                    secs(6.0),
                    ClipSource::Media {
                        media: MediaId(2),
                        video_stream: Some(0),
                        audio_stream: None,
                    },
                    Time::ZERO,
                    Some(secs(10.0)),
                ),
            )
            .unwrap();
        match operation {
            0 => {
                tl.split(&[other], secs(6.0)).unwrap();
            }
            1 => {
                tl.speed_range(
                    secs(6.0),
                    secs(7.0),
                    Speed::from_factor(2.0),
                    None,
                    Some(&[2]),
                )
                .unwrap();
            }
            _ => {
                tl.delete_range(secs(6.0), secs(7.0), Some(&[2]), false)
                    .unwrap();
            }
        }
        assert_eq!(tl.clip(a).unwrap().edit_link, Some(link));
        assert_eq!(
            tl.clip(b).unwrap().edit_link,
            Some(link),
            "unrelated edit {operation} must not unlink clips"
        );
    }
}

#[test]
fn unlinked_predecessor_cannot_indirectly_retime_one_linked_survivor() {
    for operation in 0..3 {
        let mut tl = Timeline::with_tracks(2);
        let prefix = tl
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    secs(2.0),
                    ClipSource::Media {
                        media: MediaId(1),
                        video_stream: Some(0),
                        audio_stream: None,
                    },
                    Time::ZERO,
                    Some(secs(10.0)),
                ),
            )
            .unwrap();
        let a = tl
            .insert_clip(
                0,
                Clip::new(
                    secs(2.0),
                    secs(2.0),
                    ClipSource::Color([255; 4]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        let b = tl
            .insert_clip(
                1,
                Clip::new(
                    secs(2.0),
                    secs(2.0),
                    ClipSource::Color([255; 4]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        tl.link_clips(&[a, b]).unwrap();
        tl.tracks[0].magnetic = true;
        let before = tl.clone();
        let result = match operation {
            0 => tl.set_speed(&[prefix], Speed::from_factor(2.0), None),
            1 => tl.trim_end(prefix, secs(1.0)).map(|_| ()),
            _ => tl.retime_edge(&[prefix], Edge::End, secs(1.0)).map(|_| ()),
        };
        assert_eq!(result, Err(EditError::Overlap), "indirect edit {operation}");
        assert_eq!(tl, before);
    }
}

#[test]
fn magnetic_toggle_and_direct_insertion_cannot_displace_one_link_partner() {
    let (mut tl, a, b) = fixture();
    tl.link_clips(&[a, b]).unwrap();
    let before = tl.clone();
    assert_eq!(tl.set_magnetic(0, true), Err(EditError::Overlap));
    assert_eq!(tl, before);
    tl.unlink_clips(&[a]).unwrap();
    tl.set_magnetic(0, true).unwrap();
    tl.link_clips(&[a, b]).unwrap();
    let before = tl.clone();
    assert_eq!(
        tl.insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                secs(1.0),
                ClipSource::Color([0; 4]),
                Time::ZERO,
                None
            )
        ),
        Err(EditError::Overlap)
    );
    assert_eq!(tl, before);
}
