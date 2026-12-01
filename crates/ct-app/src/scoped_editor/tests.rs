use super::*;
use ct_model::{Clip, ClipSource, EditResult, Group, Time, Timeline};

fn fixture() -> (Project, ClipId, ClipId) {
    let mut child = Timeline::with_tracks(2);
    let id = child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Color([255; 4]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let mut p = Project::default();
    let group = p
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::from_seconds(4.0),
                Time::from_seconds(2.0),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_seconds(2.0)),
            ),
        )
        .unwrap();
    (p, group, id)
}

#[test]
fn navigation_is_clean_and_child_edits_are_immediately_root_history() {
    let (p, group, child) = fixture();
    let mut editor = ScopedEditor::new(p.clone());
    assert!(editor.focus(vec![group]));
    assert_eq!(editor.project().timeline.end(), Time::from_seconds(2.0));
    assert!(!editor.is_dirty() && !editor.can_undo());
    editor
        .apply("Move child", |p| {
            p.timeline.move_clips(&[child], Time::from_seconds(1.0), 0)
        })
        .unwrap();
    assert_eq!(
        editor
            .root_project()
            .timeline
            .at_path(&[group])
            .unwrap()
            .clip(child)
            .unwrap()
            .start,
        Time::from_seconds(1.0)
    );
    editor.focus(Vec::new());
    assert_eq!(editor.undo_label(), Some("Move child"));
    assert!(editor.undo());
    assert_eq!(editor.root_project(), &p);
    assert!(editor.redo());
    editor.focus(vec![group]);
    assert_eq!(
        editor.project().timeline.clip(child).unwrap().start,
        Time::from_seconds(1.0)
    );
}

#[test]
fn root_edit_while_focused_refreshes_child_and_is_one_global_undo() {
    let (p, group, child) = fixture();
    let mut editor = ScopedEditor::new(p.clone());
    editor.focus(vec![group]);
    editor
        .apply_root_edit("Whole project", |root| {
            root.settings.background = [10, 20, 30, 255];
            root.timeline.at_path_mut(&[group]).unwrap().move_clips(
                &[child],
                Time::from_seconds(1.0),
                0,
            )
        })
        .unwrap();
    assert_eq!(editor.path(), [group]);
    assert_eq!(
        editor.project().timeline.clip(child).unwrap().start,
        Time::from_seconds(1.0)
    );
    assert!(editor.undo());
    assert_eq!(editor.root_project(), &p);
    assert!(!editor.can_undo());
}

#[test]
fn focused_gestures_are_one_global_undo_step() {
    let (p, group, child) = fixture();
    let mut editor = ScopedEditor::new(p.clone());
    editor.focus(vec![group]);
    let gesture = editor.begin_gesture("Drag child");
    assert_eq!(
        gesture.before().timeline.clip(child).unwrap().start,
        Time::ZERO
    );
    for n in 1..=6 {
        let mut next = gesture.before().clone();
        next.timeline
            .move_clips(&[child], Time::from_millis(n * 100), 0)
            .unwrap();
        editor.apply_untracked(|p| *p = next);
    }
    editor.end_gesture(gesture);
    editor.focus(Vec::new());
    assert!(editor.undo());
    assert_eq!(editor.root_project(), &p);
    assert!(!editor.can_undo());
}

#[test]
fn shared_settings_and_media_ids_survive_focused_edits() {
    let (p, group, _) = fixture();
    let mut editor = ScopedEditor::new(p);
    editor.focus(vec![group]);
    let id = editor
        .apply("Shared settings", |p| -> EditResult<_> {
            p.settings.sample_rate = 44_100;
            Ok(p.new_media_id())
        })
        .unwrap();
    editor.focus(Vec::new());
    assert_eq!(editor.project().settings.sample_rate, 44_100);
    let next = editor
        .apply("Next media", |p| -> EditResult<_> { Ok(p.new_media_id()) })
        .unwrap();
    assert_ne!(id, next);
}

#[test]
fn undoing_group_creation_prunes_an_open_group_view() {
    let (p, _, _) = fixture();
    let mut editor = ScopedEditor::new(Project::default());
    editor
        .apply("Load group", |root| -> EditResult<()> {
            *root = p;
            Ok(())
        })
        .unwrap();
    let id = editor.project().timeline.tracks[0].clips[0].id;
    editor.focus(vec![id]);
    assert!(editor.undo());
    assert!(editor.path().is_empty());
    assert_eq!(editor.project(), editor.root_project());
    assert!(editor.redo());
    assert!(editor.focus(vec![id]));
}

#[test]
fn failed_focused_edits_do_not_publish_partial_changes() {
    let (p, group, _) = fixture();
    let mut editor = ScopedEditor::new(p.clone());
    editor.focus(vec![group]);
    let failed = editor.apply("Fail", |view| -> EditResult<()> {
        view.settings.sample_rate = 8_000;
        Err(ct_model::EditError::Nothing)
    });
    assert!(failed.is_err());
    assert_eq!(editor.root_project(), &p);
    assert!(!editor.can_undo());
}

#[test]
fn group_canvas_edits_keep_the_root_canvas_and_save_the_complete_project() {
    let (p, group, _) = fixture();
    let root_canvas = p.settings.canvas;
    let mut doc = crate::document::Document::new(p, None);
    doc.editor.focus(vec![group]);
    doc.editor
        .apply("Canvas", |p| -> EditResult<()> {
            p.settings.canvas = [640, 480];
            Ok(())
        })
        .unwrap();
    assert_eq!(doc.project().settings.canvas, [640, 480]);
    assert_eq!(doc.root_project().settings.canvas, root_canvas);
    let dir = std::env::temp_dir().join(format!("ct-group-document-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("scoped.ctproj");
    doc.save_as(&path).unwrap();
    let saved = Project::load(&path).unwrap();
    assert_eq!(saved.timeline, doc.root_project().timeline);
    assert_eq!(saved.settings.canvas, root_canvas);
    assert_eq!(
        saved.timeline.canvas_at_path(&[group], root_canvas),
        Some([640, 480])
    );
    assert!(!doc.is_dirty());
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_dir(&dir);
}

#[test]
fn focused_insert_checks_depth_against_the_complete_root() {
    let mut timeline = Timeline::with_tracks(1);
    timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(1.0),
                ClipSource::Color([255; 4]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let mut path = Vec::new();
    for _ in 0..ct_model::timeline::MAX_GROUP_DEPTH {
        let mut outer = Timeline::with_tracks(1);
        let id = outer
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(1.0),
                    ClipSource::Group(Box::new(Group::new(timeline))),
                    Time::ZERO,
                    Some(Time::from_seconds(1.0)),
                ),
            )
            .unwrap();
        path.insert(0, id);
        timeline = outer;
    }
    let mut p = Project::default();
    p.timeline = timeline;
    let mut editor = ScopedEditor::new(p.clone());
    assert!(editor.focus(path));
    let child = editor.project().timeline.tracks[0].clips[0].id;
    assert!(
        editor
            .apply_edit("Too deep", |p| p.timeline.group_clips(&[child]))
            .is_err()
    );
    assert_eq!(editor.root_project(), &p);
    assert!(!editor.can_undo());
}
