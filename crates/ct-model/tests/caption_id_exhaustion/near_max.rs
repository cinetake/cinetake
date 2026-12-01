//! Near-limit Group ownership, phased edits and ordinary adoption controls.
use super::*;

fn near_group(top: u64) -> (Project, ct_model::ClipId) {
    let (mut project, group) = group_with_child_id(Some(top));
    project.timeline.captions.cues = vec![
        cue(0, 10000, 11000, "parent-zero"),
        cue(1, 12000, 13000, "parent-one"),
    ];
    (loaded(project), group)
}

#[test]
fn ungroup_child_max_minus_one_preserves_parent_identities_and_one_undo() {
    let (before, group) = near_group(u64::MAX - 1);
    let occupied: BTreeSet<_> = before
        .timeline
        .tracks
        .iter()
        .flat_map(|track| {
            std::iter::once(track.id.0).chain(track.clips.iter().map(|clip| clip.id.0))
        })
        .collect();
    let remaining = before.timeline.tracks[0].clips[1].clone();
    let source_cue = before.timeline.at_path(&[group]).unwrap().captions.cues[0].clone();
    let mut editor = Editor::new(before.clone());
    let created = editor
        .apply("Ungroup near-limit child cue", |project| {
            project.timeline.ungroup_clip(group)
        })
        .unwrap();
    assert_eq!(created.len(), 1);
    assert!(!occupied.contains(&created[0].0));
    assert!(editor.project().timeline.clip(group).is_none());
    assert_eq!(
        editor.project().timeline.clip(remaining.id),
        Some(&remaining)
    );
    let child = editor.project().timeline.clip(created[0]).unwrap();
    assert_eq!((child.start, child.duration), (ms(0), ms(1000)));
    assert_eq!(child.source, ClipSource::Color([100, 120, 140, 255]));
    let cues = &editor.project().timeline.captions.cues;
    assert_eq!(cues.len(), 3);
    assert!(![0, 1].contains(&cues[0].id.0));
    let mut expected = source_cue;
    expected.id = cues[0].id;
    assert_eq!(cues[0], expected);
    assert_eq!(&cues[1..], &before.timeline.captions.cues);
    one_undo(&mut editor, &before);
}

#[test]
fn copying_child_max_minus_one_is_exact_and_does_not_open_history_control() {
    let (before, group) = near_group(u64::MAX - 1);
    let editor = Editor::new(before.clone());
    let copied = editor.project().timeline.copy_clips(&[group]);
    assert_eq!(copied.clips.len(), 1);
    assert_eq!(copied.clips[0].1, *before.timeline.clip(group).unwrap());
    assert_eq!(copied.duration, ms(1000));
    no_history(&editor, &before);
}

fn paste_near_limit_groups_then_insert_ordinary(top: u64) {
    let (mut project, first_source) = group_with_child_id(Some(top));
    // Install an earlier sibling through ordinary insertion, not Paste/remap.
    // Its child-local IDs may legally equal the first source's child-local IDs.
    let mut prior = project.timeline.clip(first_source).unwrap().clone();
    prior.start = ms(2000);
    let second_source = project.timeline.insert_clip(0, prior).unwrap();
    assert_eq!((first_source.0, second_source.0), (3, 5));
    project.timeline.captions.cues = vec![
        cue(0, 10000, 11000, "parent-zero"),
        cue(1, 12000, 13000, "parent-one"),
    ];
    let before = loaded(project);
    let original = before.timeline.tracks[0].clips.clone();
    let original_track_ids: BTreeSet<_> = before
        .timeline
        .tracks
        .iter()
        .map(|track| track.id.0)
        .collect();
    let occupied: BTreeSet<_> = original
        .iter()
        .map(|clip| clip.id.0)
        .chain(original_track_ids.iter().copied())
        .collect();
    assert_eq!(occupied, BTreeSet::from([1, 2, 3, 4, 5]));
    let copied = before.timeline.copy_clips(&[first_source, second_source]);
    let copied_before = copied.clone();
    assert_eq!(copied.clips.len(), 2);
    let mut editor = Editor::new(before.clone());
    let ids = editor
        .apply("Paste two near-limit groups", |project| {
            project.timeline.paste(&copied, ms(4000), 0)
        })
        .unwrap();
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0], ids[1]);
    assert_eq!(&editor.project().timeline.tracks[0].clips[..3], &original);
    assert_eq!(editor.project().timeline.captions, before.timeline.captions);
    let mut newly_used = BTreeSet::new();
    for (index, id) in ids.iter().enumerate() {
        assert!(!occupied.contains(&id.0));
        assert!(newly_used.insert(id.0));
        let wrapper = editor.project().timeline.clip(*id).unwrap();
        assert_eq!(
            (wrapper.start, wrapper.duration),
            (ms(if index == 0 { 4000 } else { 6000 }), ms(1000))
        );
        let child = editor.project().timeline.at_path(&[*id]).unwrap();
        assert_eq!(child.tracks.len(), 1);
        assert_eq!(child.tracks[0].clips.len(), 1);
        for fresh in [child.tracks[0].id.0, child.tracks[0].clips[0].id.0] {
            assert!(!occupied.contains(&fresh));
            assert!(
                newly_used.insert(fresh),
                "both inserted instances retain fresh structural identity"
            );
        }
        let source_id = if index == 0 {
            first_source
        } else {
            second_source
        };
        let mut expected = before.timeline.at_path(&[source_id]).unwrap().captions.cues[0].clone();
        assert_eq!(child.captions.cues.len(), 1);
        expected.id = child.captions.cues[0].id;
        assert_eq!(child.captions.cues[0], expected);
    }
    assert_eq!(copied, copied_before);
    one_undo(&mut editor, &before);
    let after_paste = editor.project().clone();
    // A caller counter that merely survived the remap must also remain usable
    // for the next ordinary edit; it cannot be left poisoned at MAX.
    let ordinary = editor
        .apply("Insert ordinary picture after paste", |project| {
            project.timeline.insert_clip(
                0,
                Clip::new(
                    ms(8000),
                    ms(1000),
                    ClipSource::Color([9, 8, 7, 255]),
                    Time::ZERO,
                    None,
                ),
            )
        })
        .unwrap();
    assert!(!occupied.contains(&ordinary.0));
    assert!(!newly_used.contains(&ordinary.0));
    for clip in after_paste
        .timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
    {
        assert_eq!(editor.project().timeline.clip(clip.id), Some(clip));
    }
    assert_eq!(editor.project().timeline.captions, before.timeline.captions);
    let after_insert = editor.project().clone();
    unique_and_serializable(&after_insert);
    assert_eq!(editor.undo_id(), Some(2));
    assert!(editor.undo());
    assert_eq!(editor.project(), &after_paste);
    assert!(editor.redo());
    assert_eq!(editor.project(), &after_insert);
    assert_eq!(copied, copied_before);
}

#[test]
fn paste_two_child_max_minus_one_groups_reserves_prior_ids_and_retains_a_usable_counter() {
    paste_near_limit_groups_then_insert_ordinary(u64::MAX - 1);
}

#[test]
fn paste_child_max_minus_three_reserves_space_for_outer_wrapper_and_next_command() {
    // One child needs a track, a clip and a cue. Starting from MAX-3 can finish
    // that child at MAX but still leaves the outer wrapper allocation pending.
    paste_near_limit_groups_then_insert_ordinary(u64::MAX - 3);
}

#[test]
fn nonripple_delete_after_max_minus_one_retains_exact_phased_fragments() {
    let mut project = edges();
    project.timeline.captions.cues[0].id = CaptionId(u64::MAX - 1);
    project.timeline.captions.cues[0].fade =
        Some(CaptionFade::with_durations(ms(1000), ms(1000), Time::ZERO).unwrap());
    let before = loaded(project);
    let mut editor = Editor::new(before.clone());
    editor
        .apply("Delete near-limit cue middle", |project| {
            project
                .timeline
                .captions
                .delete_range(ms(200), ms(400), false);
            Ok::<_, ()>(())
        })
        .unwrap();
    let cues = &editor.project().timeline.captions.cues;
    assert_eq!(cues.len(), 4);
    assert_eq!(
        (cues[0].id, cues[0].start, cues[0].end),
        (CaptionId(u64::MAX - 1), ms(0), ms(200))
    );
    assert!(![0, 1, u64::MAX - 1].contains(&cues[1].id.0));
    assert_eq!((cues[1].start, cues[1].end), (ms(400), ms(1000)));
    assert_eq!(cues[0].fade.as_ref().unwrap().opacity_at(ms(125)), 0.125);
    assert_eq!(cues[1].fade.as_ref().unwrap().opacity_at(ms(100)), 0.5);
    assert_eq!(cues[1].text, before.timeline.captions.cues[0].text);
    assert_eq!(
        cues[1].identifier,
        before.timeline.captions.cues[0].identifier
    );
    assert_eq!(cues[1].settings, before.timeline.captions.cues[0].settings);
    assert_eq!(&cues[2..], &before.timeline.captions.cues[1..]);
    one_undo(&mut editor, &before);
}

#[test]
fn follow_after_max_minus_one_allocates_one_portion_without_trailing_overflow() {
    let mut project = Project::default();
    for start in [0, 1000] {
        project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    ms(start),
                    ms(1000),
                    ClipSource::Color([30, 60, 90, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
    }
    let second = project.timeline.tracks[0].clips[1].id;
    let mut animated = cue(u64::MAX - 1, 0, 2000, "animated-near");
    animated.fade = Some(CaptionFade::with_durations(ms(2000), ms(1000), Time::ZERO).unwrap());
    project.timeline.captions.cues = vec![
        animated,
        cue(0, 4000, 5000, "zero"),
        cue(1, 5000, 6000, "one"),
    ];
    let before = loaded(project);
    let mut editor = Editor::new(before.clone());
    editor
        .apply("Move second picture with near-limit cue", |project| {
            project.timeline.move_clips(&[second], -ms(500), 1)
        })
        .unwrap();
    let cues = &editor.project().timeline.captions.cues;
    assert_eq!(cues.len(), 4);
    assert_eq!(
        (cues[0].id, cues[0].start, cues[0].end),
        (CaptionId(u64::MAX - 1), ms(0), ms(1000))
    );
    assert!(![0, 1, u64::MAX - 1].contains(&cues[1].id.0));
    assert_eq!((cues[1].start, cues[1].end), (ms(500), ms(1500)));
    assert_eq!(cues[0].fade.as_ref().unwrap().opacity_at(ms(750)), 0.75);
    assert_eq!(cues[1].fade.as_ref().unwrap().opacity_at(ms(250)), 1.0);
    assert_eq!(&cues[2..], &before.timeline.captions.cues[1..]);
    one_undo(&mut editor, &before);
}

#[test]
fn parent_caption_collision_is_readdressed_after_child_remap_control() {
    let (mut project, group) = group_with_child_id(Some(1));
    project
        .timeline
        .captions
        .cues
        .push(cue(7, 3000, 4000, "parent-seven"));
    let before = loaded(project);
    assert_eq!(group.0, 3);
    assert_eq!(before.timeline.tracks[0].clips[1].id.0, 4);
    let source = before.timeline.at_path(&[group]).unwrap().captions.cues[0].clone();
    let mut editor = Editor::new(before.clone());
    let clips = editor
        .apply("Ungroup caption collision control", |project| {
            project.timeline.ungroup_clip(group)
        })
        .unwrap();
    // Ordinary structural numbering remains unchanged: track5, clip6, cue7.
    // The child cue's remapped7 conflicts with the parent-local7 and is adopted8.
    assert_eq!(clips.iter().map(|id| id.0).collect::<Vec<_>>(), [6]);
    assert_eq!(editor.project().timeline.tracks[0].id.0, 5);
    let cues = &editor.project().timeline.captions.cues;
    assert_eq!(cues.len(), 2);
    assert_eq!(cues[0].id, CaptionId(8));
    let mut expected = source;
    expected.id = CaptionId(8);
    assert_eq!(cues[0], expected);
    assert_eq!(cues[1], before.timeline.captions.cues[0]);
    one_undo(&mut editor, &before);
}
