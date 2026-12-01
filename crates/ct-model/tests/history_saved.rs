//! Saving identifies a project state, independently of monotonic cache revisions.

use ct_model::{Editor, Project};

fn change(editor: &mut Editor, value: u8) {
    editor
        .apply("Change background", |project| {
            project.settings.background[0] = value;
            Ok::<_, ()>(())
        })
        .unwrap();
}

fn live(editor: &mut Editor, value: u8) {
    editor.apply_untracked(|project| project.settings.background[0] = value);
}

fn value(editor: &Editor) -> u8 {
    editor.project().settings.background[0]
}

#[test]
fn undo_reaches_the_saved_state_without_rewinding_cache_revision() {
    let mut editor = Editor::new(Project::default());
    editor.mark_saved();
    change(&mut editor, 1);
    let edited_revision = editor.revision();
    assert!(editor.is_dirty());
    assert!(editor.undo());
    assert_eq!(value(&editor), 0);
    assert!(!editor.is_dirty());
    assert!(editor.revision() > edited_revision);
    let undone_revision = editor.revision();
    assert!(editor.redo());
    assert_eq!(value(&editor), 1);
    assert!(editor.is_dirty());
    assert!(editor.revision() > undone_revision);
}

#[test]
fn redo_reaches_a_state_saved_after_an_edit() {
    let mut editor = Editor::new(Project::default());
    change(&mut editor, 1);
    editor.mark_saved();
    assert!(editor.undo());
    assert!(editor.is_dirty());
    assert!(editor.redo());
    assert_eq!(value(&editor), 1);
    assert!(!editor.is_dirty());
}

#[test]
fn a_new_branch_at_the_saved_stack_depth_is_a_different_state() {
    let mut editor = Editor::new(Project::default());
    change(&mut editor, 1);
    change(&mut editor, 2);
    editor.mark_saved();
    let abandoned = editor.undo_id();
    assert!(editor.undo());
    assert!(editor.is_dirty());
    change(&mut editor, 3);
    assert_ne!(editor.undo_id(), abandoned);
    assert!(!editor.can_redo());
    assert!(editor.is_dirty());
    assert!(editor.undo());
    assert_eq!(value(&editor), 1);
    assert!(editor.is_dirty());
    assert!(editor.redo());
    assert_eq!(value(&editor), 3);
    assert!(editor.is_dirty());
}

#[test]
fn unchanged_commands_and_empty_gestures_keep_the_saved_state() {
    let mut editor = Editor::new(Project::default());
    change(&mut editor, 1);
    editor.mark_saved();
    let undo = editor.undo_id();
    let revision = editor.revision();
    change(&mut editor, 1);
    let gesture = editor.begin_gesture("No change");
    editor.end_gesture(gesture);
    assert!(!editor.is_dirty());
    assert_eq!(editor.undo_id(), undo);
    assert_eq!(editor.revision(), revision);
}

#[test]
fn a_live_gesture_returning_to_its_start_is_clean_and_has_no_step() {
    let mut editor = Editor::new(Project::default());
    change(&mut editor, 1);
    editor.mark_saved();
    let undo = editor.undo_id();
    let gesture = editor.begin_gesture("Drag away and back");
    live(&mut editor, 2);
    assert!(editor.is_dirty());
    live(&mut editor, 1);
    editor.end_gesture(gesture);
    assert_eq!(value(&editor), 1);
    assert!(!editor.is_dirty());
    assert_eq!(editor.undo_id(), undo);
}

#[test]
fn a_cancelled_gesture_restores_the_saved_state_and_history() {
    let mut editor = Editor::new(Project::default());
    change(&mut editor, 1);
    editor.mark_saved();
    let undo = editor.undo_id();
    let gesture = editor.begin_gesture("Cancel drag");
    live(&mut editor, 2);
    editor.cancel_gesture(gesture);
    assert_eq!(value(&editor), 1);
    assert!(!editor.is_dirty());
    assert_eq!(editor.undo_id(), undo);
    assert!(editor.undo());
    assert!(editor.is_dirty());
    assert!(editor.redo());
    assert!(!editor.is_dirty());
}

#[test]
fn reopened_steps_form_one_step_back_to_the_saved_state() {
    let mut editor = Editor::new(Project::default());
    change(&mut editor, 1);
    editor.mark_saved();
    let since = editor.undo_id();
    change(&mut editor, 2);
    change(&mut editor, 3);
    let gesture = editor.reopen_gesture(since, "Combined control gesture");
    live(&mut editor, 4);
    editor.end_gesture(gesture);
    assert!(editor.is_dirty());
    assert!(editor.undo());
    assert_eq!(value(&editor), 1);
    assert_eq!(editor.undo_id(), since);
    assert!(!editor.is_dirty());
    assert!(editor.redo());
    assert_eq!(value(&editor), 4);
    assert!(editor.is_dirty());
}

#[test]
fn reopening_a_saved_step_without_changing_it_keeps_its_saved_identity() {
    let mut editor = Editor::new(Project::default());
    change(&mut editor, 1);
    editor.mark_saved();
    let gesture = editor.reopen_gesture(None, "Coalesced control gesture");
    editor.end_gesture(gesture);
    assert_eq!(value(&editor), 1);
    assert!(!editor.is_dirty());
    assert!(editor.undo());
    assert!(editor.is_dirty());
    assert!(editor.redo());
    assert!(!editor.is_dirty());
}

#[test]
fn saving_the_current_live_value_survives_finish_undo_and_redo() {
    let mut editor = Editor::new(Project::default());
    let gesture = editor.begin_gesture("Drag");
    live(&mut editor, 1);
    editor.mark_saved();
    assert!(!editor.is_dirty());
    editor.end_gesture(gesture);
    assert!(!editor.is_dirty());
    assert!(editor.undo());
    assert!(editor.is_dirty());
    assert!(editor.redo());
    assert_eq!(value(&editor), 1);
    assert!(!editor.is_dirty());
}

#[test]
fn saving_an_intermediate_value_does_not_save_either_gesture_endpoint() {
    let mut editor = Editor::new(Project::default());
    let gesture = editor.begin_gesture("Drag past saved value");
    live(&mut editor, 1);
    editor.mark_saved();
    live(&mut editor, 2);
    editor.end_gesture(gesture);
    assert!(editor.is_dirty());
    assert!(editor.undo());
    assert_eq!(value(&editor), 0);
    assert!(editor.is_dirty());
    assert!(editor.redo());
    assert_eq!(value(&editor), 2);
    assert!(editor.is_dirty());
}

#[test]
fn cancelling_after_a_mid_gesture_save_keeps_the_restored_start_dirty() {
    let mut editor = Editor::new(Project::default());
    let gesture = editor.begin_gesture("Cancel after saving");
    live(&mut editor, 1);
    editor.mark_saved();
    editor.cancel_gesture(gesture);
    assert_eq!(value(&editor), 0);
    assert!(editor.is_dirty());
    assert!(!editor.can_undo());
}

#[test]
fn saving_after_returning_to_the_start_remains_clean_when_the_gesture_ends() {
    let mut editor = Editor::new(Project::default());
    let gesture = editor.begin_gesture("Save a returned drag");
    live(&mut editor, 1);
    live(&mut editor, 0);
    editor.mark_saved();
    editor.end_gesture(gesture);
    assert_eq!(value(&editor), 0);
    assert!(!editor.is_dirty());
    assert!(!editor.can_undo());
}

#[test]
fn saving_within_a_reopened_gesture_preserves_its_actual_endpoints() {
    let mut editor = Editor::new(Project::default());
    change(&mut editor, 1);
    let since = editor.undo_id();
    change(&mut editor, 2);
    let gesture = editor.reopen_gesture(since, "Reopened saved gesture");
    live(&mut editor, 3);
    editor.mark_saved();
    editor.end_gesture(gesture);
    assert!(!editor.is_dirty());
    assert!(editor.undo());
    assert_eq!(value(&editor), 1);
    assert!(editor.is_dirty());
    assert!(editor.redo());
    assert_eq!(value(&editor), 3);
    assert!(!editor.is_dirty());
}

#[test]
fn an_untracked_noop_after_saving_a_live_value_keeps_it_clean() {
    let mut editor = Editor::new(Project::default());
    let gesture = editor.begin_gesture("Saved live control");
    live(&mut editor, 1);
    editor.mark_saved();
    let saved_revision = editor.revision();
    live(&mut editor, 1);
    assert!(!editor.is_dirty());
    assert_eq!(editor.revision(), saved_revision);
    editor.end_gesture(gesture);
    assert!(!editor.is_dirty());
    assert!(editor.undo());
    assert!(editor.is_dirty());
    assert!(editor.redo());
    assert!(!editor.is_dirty());
}

#[test]
fn cancelling_a_returned_drag_keeps_its_new_saved_alias_clean() {
    let mut editor = Editor::new(Project::default());
    let gesture = editor.begin_gesture("Cancel a returned saved drag");
    live(&mut editor, 1);
    live(&mut editor, 0);
    editor.mark_saved();
    editor.cancel_gesture(gesture);
    assert_eq!(value(&editor), 0);
    assert!(!editor.is_dirty());
    assert!(!editor.can_undo());
}
