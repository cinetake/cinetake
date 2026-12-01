//! Existing public caption APIs must accept every currently valid saved CaptionId.
use std::collections::BTreeSet;

use ct_model::captions::{Caption, CaptionFade, CaptionId, CaptionTrack};
use ct_model::{Clip, ClipSource, Editor, Group, Project, Time, Timeline};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

fn cue(id: u64, start: i64, end: i64, text: &str) -> Caption {
    // Construct each cue before installing its high ID. Fixture setup itself never
    // calls add against a track already containing MAX.
    let mut track = CaptionTrack::default();
    track.add(ms(start), ms(end), text.into());
    let mut cue = track.cues.remove(0);
    cue.id = CaptionId(id);
    cue.identifier = Some(format!("source-{text}"));
    cue.settings = "align:start".into();
    cue
}

fn loaded(mut project: Project) -> Project {
    project.timeline.captions.sort();
    project.timeline.validate().unwrap();
    let json = project.to_json(None).unwrap();
    let loaded = Project::from_json(&json, None).unwrap();
    assert_eq!(loaded.timeline, project.timeline);
    assert_eq!(loaded.to_json(None).unwrap(), json);
    loaded
}

fn edges() -> Project {
    let mut project = Project::default();
    project.timeline.captions.cues = vec![
        cue(u64::MAX, 0, 1000, "edge"),
        cue(0, 2000, 3000, "zero"),
        cue(1, 3000, 4000, "one"),
    ];
    loaded(project)
}

fn unique_and_serializable(project: &Project) {
    let ids: BTreeSet<_> = project
        .timeline
        .captions
        .cues
        .iter()
        .map(|cue| cue.id.0)
        .collect();
    assert_eq!(ids.len(), project.timeline.captions.cues.len());
    project.timeline.validate().unwrap();
    let json = project.to_json(None).unwrap();
    assert_eq!(
        Project::from_json(&json, None).unwrap().timeline,
        project.timeline
    );
}

fn one_undo(editor: &mut Editor, before: &Project) {
    let after = editor.project().clone();
    unique_and_serializable(&after);
    assert_eq!(editor.undo_id(), Some(1));
    assert!(editor.undo());
    assert_eq!(editor.project(), before);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.project(), &after);
    assert!(!editor.can_redo());
}

fn no_history(editor: &Editor, before: &Project) {
    assert_eq!(editor.project(), before);
    assert_eq!(editor.revision(), 0);
    assert_eq!(editor.undo_id(), None);
    assert!(!editor.can_undo());
    assert!(!editor.can_redo());
}

#[test]
fn currently_valid_zero_and_max_caption_ids_load_without_rewriting_control() {
    let project = edges();
    assert_eq!(
        project
            .timeline
            .captions
            .cues
            .iter()
            .map(|cue| cue.id.0)
            .collect::<Vec<_>>(),
        [u64::MAX, 0, 1]
    );
    assert_eq!(
        project
            .timeline
            .captions
            .cue(CaptionId(u64::MAX))
            .unwrap()
            .text,
        "edge"
    );
    assert_eq!(
        project.timeline.captions.cue(CaptionId(0)).unwrap().text,
        "zero"
    );
    unique_and_serializable(&project);
}

#[test]
fn ordinary_add_and_split_keep_existing_ids_control() {
    let mut track = CaptionTrack::default();
    let first = track.add(ms(0), ms(1000), "first".into());
    let second = track.add(ms(2000), ms(3000), "second".into());
    assert_eq!((first, second), (CaptionId(1), CaptionId(2)));
    track.split_at(ms(500));
    assert_eq!(
        track
            .cues
            .iter()
            .map(|cue| (cue.id.0, cue.start, cue.end))
            .collect::<Vec<_>>(),
        [
            (1, ms(0), ms(500)),
            (3, ms(500), ms(1000)),
            (2, ms(2000), ms(3000))
        ]
    );
    track.validate().unwrap();
}

#[test]
fn add_after_loaded_max_chooses_an_unused_id_and_preserves_one_undo() {
    let before = edges();
    let old_cues = before.timeline.captions.cues.clone();
    let mut editor = Editor::new(before.clone());
    let fresh = editor
        .apply("Add generated cue", |project| {
            Ok::<_, ()>(
                project
                    .timeline
                    .captions
                    .add(ms(5000), ms(6000), "new".into()),
            )
        })
        .unwrap();
    assert!(![0, 1, u64::MAX].contains(&fresh.0));
    assert_eq!(&editor.project().timeline.captions.cues[..3], &old_cues);
    let added = editor.project().timeline.captions.cue(fresh).unwrap();
    assert_eq!(
        (added.start, added.end, added.text.as_str()),
        (ms(5000), ms(6000), "new")
    );
    one_undo(&mut editor, &before);
}

#[test]
fn split_loaded_max_keeps_head_identity_and_allocates_a_unique_tail() {
    let before = edges();
    let mut editor = Editor::new(before.clone());
    editor
        .apply("Split generated cue", |project| {
            project.timeline.captions.split_at(ms(500));
            Ok::<_, ()>(())
        })
        .unwrap();
    let cues = &editor.project().timeline.captions.cues;
    assert_eq!(cues.len(), 4);
    assert_eq!(
        (cues[0].id, cues[0].start, cues[0].end),
        (CaptionId(u64::MAX), ms(0), ms(500))
    );
    assert!(![0, 1, u64::MAX].contains(&cues[1].id.0));
    assert_eq!((cues[1].start, cues[1].end), (ms(500), ms(1000)));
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
fn split_without_a_crossing_cue_is_a_true_noop_with_loaded_max() {
    let before = edges();
    let mut editor = Editor::new(before.clone());
    editor
        .apply("No crossing cue", |project| {
            project.timeline.captions.split_at(ms(5000));
            Ok::<_, ()>(())
        })
        .unwrap();
    no_history(&editor, &before);
}

#[test]
fn nonripple_delete_with_loaded_max_keeps_both_fragments_without_aliasing() {
    let before = edges();
    let mut editor = Editor::new(before.clone());
    editor
        .apply("Delete cue middle", |project| {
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
        (CaptionId(u64::MAX), ms(0), ms(200))
    );
    assert!(![0, 1, u64::MAX].contains(&cues[1].id.0));
    assert_eq!(
        (cues[1].start, cues[1].end, cues[1].text.as_str()),
        (ms(400), ms(1000), "edge")
    );
    assert_eq!(&cues[2..], &before.timeline.captions.cues[1..]);
    one_undo(&mut editor, &before);
}

#[test]
fn deletion_outside_all_cues_is_a_true_noop_with_loaded_max() {
    let before = edges();
    let mut editor = Editor::new(before.clone());
    editor
        .apply("Delete outside cues", |project| {
            project
                .timeline
                .captions
                .delete_range(ms(5000), ms(6000), false);
            Ok::<_, ()>(())
        })
        .unwrap();
    no_history(&editor, &before);
}

#[test]
fn unchanged_track_policy_does_not_allocate_cue_ids_or_history() {
    let before = edges();
    assert!(!before.timeline.tracks[0].magnetic);
    let mut editor = Editor::new(before.clone());
    editor
        .apply("Retain ordinary track", |project| {
            project.timeline.set_magnetic(0, false)
        })
        .unwrap();
    no_history(&editor, &before);
}

#[test]
fn actual_clip_move_allocates_distinct_animated_caption_portions_after_loaded_max() {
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
    let mut animated = cue(u64::MAX, 0, 2000, "animated");
    animated.fade = Some(CaptionFade::with_durations(ms(2000), ms(1000), Time::ZERO).unwrap());
    project.timeline.captions.cues = vec![animated, cue(0, 4000, 5000, "zero")];
    let before = loaded(project);
    let mut editor = Editor::new(before.clone());
    editor
        .apply("Move second picture", |project| {
            project.timeline.move_clips(&[second], -ms(500), 1)
        })
        .unwrap();
    let cues = &editor.project().timeline.captions.cues;
    assert_eq!(cues.len(), 3);
    assert_eq!(
        (cues[0].id, cues[0].start, cues[0].end),
        (CaptionId(u64::MAX), ms(0), ms(1000))
    );
    assert!(![0, u64::MAX].contains(&cues[1].id.0));
    assert_eq!((cues[1].start, cues[1].end), (ms(500), ms(1500)));
    assert_eq!(cues[0].fade.as_ref().unwrap().opacity_at(ms(750)), 0.75);
    assert_eq!(cues[1].fade.as_ref().unwrap().opacity_at(ms(250)), 1.0);
    assert_eq!(cues[2], before.timeline.captions.cues[1]);
    one_undo(&mut editor, &before);
}

#[test]
fn ungroup_with_loaded_parent_max_readdresses_child_cue_without_overwriting_parent() {
    let mut child = Timeline::with_tracks(1);
    child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(1000),
                ClipSource::Color([100, 120, 140, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let child_cue = cue(0, 100, 900, "child");
    child.captions.cues.push(child_cue.clone());
    let mut project = Project::default();
    let group = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(1000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(ms(1000)),
            ),
        )
        .unwrap();
    project.timeline.captions.cues = vec![
        cue(u64::MAX, 2000, 3000, "parent"),
        cue(0, 3000, 4000, "zero"),
    ];
    let before = loaded(project);
    let mut editor = Editor::new(before.clone());
    editor
        .apply("Ungroup generated child", |project| {
            project.timeline.ungroup_clip(group)
        })
        .unwrap();
    let cues = &editor.project().timeline.captions.cues;
    assert_eq!(cues.len(), 3);
    assert!(![0, u64::MAX].contains(&cues[0].id.0));
    let mut expected = child_cue;
    expected.id = cues[0].id;
    assert_eq!(cues[0], expected);
    assert_eq!(&cues[1..], &before.timeline.captions.cues);
    one_undo(&mut editor, &before);
}

#[test]
fn a_single_split_allocation_near_max_does_not_increment_past_its_final_id() {
    let mut project = Project::default();
    project.timeline.captions.cues = vec![
        cue(u64::MAX - 1, 0, 1000, "near"),
        cue(0, 2000, 3000, "zero"),
    ];
    let before = loaded(project);
    let mut editor = Editor::new(before.clone());
    editor
        .apply("One near-limit split", |project| {
            project.timeline.captions.split_at(ms(500));
            Ok::<_, ()>(())
        })
        .unwrap();
    let cues = &editor.project().timeline.captions.cues;
    assert_eq!(cues.len(), 3);
    assert_eq!(cues[0].id, CaptionId(u64::MAX - 1));
    assert!(![0, u64::MAX - 1].contains(&cues[1].id.0));
    assert_eq!((cues[1].start, cues[1].end), (ms(500), ms(1000)));
    assert_eq!(cues[2], before.timeline.captions.cues[1]);
    one_undo(&mut editor, &before);
}

fn split_two(top: u64) {
    let mut project = Project::default();
    project.timeline.captions.cues = vec![
        cue(top, 0, 1000, "high"),
        cue(0, 0, 1000, "zero"),
        cue(1, 2000, 3000, "one"),
    ];
    let before = loaded(project);
    let mut editor = Editor::new(before.clone());
    editor
        .apply("Split two overlapping cues", |project| {
            project.timeline.captions.split_at(ms(500));
            Ok::<_, ()>(())
        })
        .unwrap();
    let track = &editor.project().timeline.captions;
    assert_eq!(track.cues.len(), 5);
    assert_eq!(track.cue(CaptionId(top)).unwrap().end, ms(500));
    assert_eq!(track.cue(CaptionId(0)).unwrap().end, ms(500));
    assert_eq!(
        track.cue(CaptionId(1)),
        before.timeline.captions.cue(CaptionId(1))
    );
    let tails: Vec<_> = track
        .cues
        .iter()
        .filter(|cue| cue.start == ms(500))
        .collect();
    assert_eq!(tails.len(), 2);
    assert_ne!(tails[0].id, tails[1].id);
    for tail in &tails {
        assert!(![0, 1, top].contains(&tail.id.0));
        assert_eq!(tail.end, ms(1000));
    }
    let texts: BTreeSet<_> = tails.iter().map(|cue| cue.text.as_str()).collect();
    assert_eq!(texts, BTreeSet::from(["high", "zero"]));
    one_undo(&mut editor, &before);
}

#[test]
fn two_split_allocations_after_max_reserve_each_new_id() {
    split_two(u64::MAX);
}

#[test]
fn two_split_allocations_after_max_minus_one_reserve_each_new_id() {
    split_two(u64::MAX - 1);
}

fn group_with_child_id(id: Option<u64>) -> (Project, ct_model::ClipId) {
    let mut child = Timeline::with_tracks(1);
    child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(1000),
                ClipSource::Color([100, 120, 140, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    if let Some(id) = id {
        child.captions.cues.push(cue(id, 100, 900, "nested"));
    }
    let mut project = Project::default();
    let group = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(1000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(ms(1000)),
            ),
        )
        .unwrap();
    // This occupied low parent ID also rejects a blind remap counter wrap to 1.
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                ms(1000),
                ms(1000),
                ClipSource::Color([10, 20, 30, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    (project, group)
}

#[test]
fn ungroup_without_child_captions_preserves_loaded_parent_max_control() {
    let (mut project, group) = group_with_child_id(None);
    project.timeline.captions.cues = vec![
        cue(u64::MAX, 2000, 3000, "parent"),
        cue(0, 3000, 4000, "zero"),
    ];
    let before = loaded(project);
    let mut editor = Editor::new(before.clone());
    editor
        .apply("Ungroup without caption allocation", |project| {
            project.timeline.ungroup_clip(group)
        })
        .unwrap();
    assert_eq!(editor.project().timeline.captions, before.timeline.captions);
    one_undo(&mut editor, &before);
}

#[test]
fn ungroup_loaded_child_max_cannot_poison_structural_remap_counter() {
    let (mut project, group) = group_with_child_id(Some(u64::MAX));
    project
        .timeline
        .captions
        .cues
        .push(cue(0, 3000, 4000, "parent"));
    let before = loaded(project);
    let mut editor = Editor::new(before.clone());
    editor
        .apply("Ungroup nested high caption", |project| {
            project.timeline.ungroup_clip(group)
        })
        .unwrap();
    let cues = &editor.project().timeline.captions.cues;
    assert_eq!(cues.len(), 2);
    assert_ne!(cues[0].id, CaptionId(0));
    assert_eq!(
        (cues[0].start, cues[0].end, cues[0].text.as_str()),
        (ms(100), ms(900), "nested")
    );
    assert_eq!(cues[1], before.timeline.captions.cues[0]);
    one_undo(&mut editor, &before);
}

#[test]
fn copying_loaded_child_max_is_readonly_control() {
    let (project, group) = group_with_child_id(Some(u64::MAX));
    let before = loaded(project);
    let saved = before.to_json(None).unwrap();
    let copied = before.timeline.copy_clips(&[group]);
    assert_eq!(copied.clips.len(), 1);
    assert_eq!(
        copied.clips[0].1.source,
        before.timeline.clip(group).unwrap().source
    );
    assert_eq!(before.to_json(None).unwrap(), saved);
}

#[test]
fn two_pastes_of_loaded_child_max_keep_parent_and_previous_insert_ids_unique() {
    let (project, group) = group_with_child_id(Some(u64::MAX));
    let before = loaded(project);
    let copied = before.timeline.copy_clips(&[group]);
    let copied_before = copied.clone();
    let original_clips = before.timeline.tracks[0].clips.clone();
    let mut editor = Editor::new(before.clone());
    let first = editor
        .apply("First generated paste", |project| {
            project.timeline.paste(&copied, ms(2000), 0)
        })
        .unwrap();
    assert_eq!(first.len(), 1);
    let after_first = editor.project().clone();
    unique_and_serializable(&after_first);
    assert_eq!(&after_first.timeline.tracks[0].clips[..2], &original_clips);
    assert!(!original_clips.iter().any(|clip| clip.id == first[0]));
    let second = editor
        .apply("Second generated paste", |project| {
            project.timeline.paste(&copied, ms(3000), 0)
        })
        .unwrap();
    assert_eq!(second.len(), 1);
    assert_ne!(first[0], second[0]);
    assert!(!original_clips.iter().any(|clip| clip.id == second[0]));
    let after_second = editor.project().clone();
    unique_and_serializable(&after_second);
    for id in [first[0], second[0]] {
        let child = after_second.timeline.at_path(&[id]).unwrap();
        assert_eq!(child.captions.cues.len(), 1);
        assert_eq!(
            (
                child.captions.cues[0].start,
                child.captions.cues[0].end,
                child.captions.cues[0].text.as_str()
            ),
            (ms(100), ms(900), "nested")
        );
    }
    assert_eq!(copied, copied_before);
    assert_eq!(editor.undo_id(), Some(2));
    assert!(editor.undo());
    assert_eq!(editor.project(), &after_first);
    assert!(editor.undo());
    assert_eq!(editor.project(), &before);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.project(), &after_first);
    assert!(editor.redo());
    assert_eq!(editor.project(), &after_second);
}

#[path = "caption_id_exhaustion/near_max.rs"]
mod near_max;
