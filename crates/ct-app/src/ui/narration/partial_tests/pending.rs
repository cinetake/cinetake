use super::*;
use crate::app::tests::TestHarness;
use egui::{Event, Modifiers, PointerButton, pos2};

fn held_pointer(h: &mut TestHarness, pressed: bool) {
    // The held edit is intentional; this outside press does not target a widget.
    h.event(Event::PointerButton {
        pos: pos2(-10.0, -10.0),
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
    h.step();
    assert_eq!(h.ctx.input(|input| input.pointer.any_down()), pressed);
}

fn partial_ready_blocks(pending: Pending) {
    let mut h = harness();
    let owner = nested_owner(app(&mut h));
    app(&mut h).doc.editor.mark_saved();
    let take = Take::begin(app(&mut h), true);
    take.fail();
    finish(app(&mut h));
    take.assert_partial(app(&mut h));
    let document = app(&mut h).doc.instance_id();
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    app(&mut h).edit_project_live_from_start(
        egui::Id::new("partial narration held edit"),
        "Unchanged drag",
        |_| Ok(()),
    );
    held_pointer(&mut h, true);
    assert!(app(&mut h).is_dragging_edit());
    let id = ready(&mut h, &take.path);
    h.step();
    assert!(app(&mut h).is_dragging_edit());
    assert!(app(&mut h).root_project().media(id).is_none());
    assert!(!app(&mut h).doc.is_dirty());
    app(&mut h).request(pending.clone());
    assert_eq!(app(&mut h).state.pending, Some(pending.clone()));
    assert_eq!(app(&mut h).doc.instance_id(), document);
    assert!(app(&mut h).is_placing_narration());
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    held_pointer(&mut h, false);
    let a = app(&mut h);
    assert_eq!(a.doc.instance_id(), document);
    assert_eq!(a.state.pending, Some(pending));
    assert!(!a.is_placing_narration());
    assert!(a.state.narration.pending.is_empty());
    assert!(a.root_project().media(id).is_some());
    let clips = media_clips(a.root_project().timeline.at_path(&owner).unwrap(), id);
    assert_eq!(clips.len(), 1);
    assert_eq!(clips[0].start, START);
    assert!(a.doc.is_dirty());
    assert!(a.doc.editor.undo());
    assert_eq!(a.root_project(), &before);
    assert_eq!(a.doc.editor.undo_id(), undo);
    assert!(!a.doc.is_dirty());
    drop(h);
    assert!(take.path.is_file());
    take.clean();
}

#[test]
fn ready_partial_narration_blocks_new_project_during_an_unchanged_drag() {
    partial_ready_blocks(Pending::NewProject);
}

#[test]
fn ready_partial_narration_blocks_close_during_an_unchanged_drag() {
    partial_ready_blocks(Pending::Quit);
}
