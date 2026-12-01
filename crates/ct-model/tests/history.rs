//! Session history must preserve early edits even after a long editing session.

use ct_model::{Editor, Project};

#[test]
fn a_long_session_can_be_undone_and_redone_in_full() {
    let original = Project::default();
    let mut editor = Editor::new(original.clone());
    let mut steps = Vec::new();
    for width in 1..=512 {
        editor
            .apply("Resize canvas", |project| {
                project.settings.canvas[0] = width;
                Ok::<_, ()>(())
            })
            .unwrap();
        steps.push(editor.undo_id().unwrap());
    }
    for step in steps.iter().rev() {
        assert_eq!(editor.undo_id(), Some(*step));
        assert!(editor.undo(), "every session command remains undoable");
    }
    assert_eq!(editor.project(), &original);
    assert!(!editor.can_undo());
    for (index, step) in steps.iter().enumerate() {
        assert_eq!(editor.redo_id(), Some(*step));
        assert!(editor.redo());
        assert_eq!(editor.project().settings.canvas[0], index as u32 + 1);
    }
    assert!(!editor.can_redo());
}

#[test]
fn long_sessions_keep_one_step_per_gesture_and_discard_only_the_redo_branch() {
    let mut editor = Editor::new(Project::default());
    for width in 1..=256 {
        let gesture = editor.begin_gesture("Resize canvas");
        for offset in 0..4 {
            editor.apply_untracked(|project| project.settings.canvas[0] = width * 4 + offset);
        }
        editor.end_gesture(gesture);
    }
    for _ in 0..128 {
        assert!(editor.undo());
    }
    assert_eq!(editor.project().settings.canvas[0], 128 * 4 + 3);
    editor
        .apply("Change height", |project| {
            project.settings.canvas[1] = 720;
            Ok::<_, ()>(())
        })
        .unwrap();
    assert!(!editor.can_redo());
    assert!(editor.undo());
    for _ in 0..128 {
        assert!(editor.undo(), "early gestures survive a new history branch");
    }
    assert_eq!(editor.project(), &Project::default());
    assert!(!editor.can_undo());
}
