//! Real marker controls preserve local source provenance and one-step history.
use super::*;
#[path = "edits/checks.rs"]
mod checks;
use checks::*;

pub(super) fn run() {
    let mut h = fresh();
    let fixture = Fixture::install(&mut h, 3);
    let target = fixture.address(0);
    let document = app(&mut h).doc.instance_id();
    app(&mut h).state.timeline.snapping = false;
    focus(&mut h, Time::from_seconds(1.0));
    let flag = fixture.flag_label(&mut h, &target);
    h.get_by_role_and_label(Role::Button, &flag).click();
    h.run_idle();
    assert_eq!(app(&mut h).state.markers.selected.as_ref(), Some(&target));
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let name = tr("marker-label");
    h.get_by_role_and_label(Role::TextInput, &name).click();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    let renamed = "Renamed source marker Ж";
    h.get_by_role_and_label(Role::TextInput, &name)
        .type_text(renamed);
    h.run_idle();
    h.key_press(Key::Escape);
    h.run_idle();
    assert!(!app(&mut h).state.markers.open);
    let named = changed(&before, &target, Time::from_seconds(10.0), renamed);
    assert!(
        app(&mut h).root_project() == &named,
        "only the addressed label may change"
    );
    one_undo_redo(&mut h, &before, &named, undo);

    let undo = app(&mut h).doc.editor.undo_id();
    let flag = fixture.flag_label(&mut h, &target);
    let from = h.get_by_role_and_label(Role::Button, &flag).rect().center();
    let half_second = app(&mut h).state.timeline.pixels_per_second * 0.5;
    drag_between(&mut h, from, from + egui::vec2(half_second, 0.0));
    h.run_idle();
    let moved = changed(&named, &target, Time::from_seconds(11.0), renamed);
    assert!(
        app(&mut h).root_project() == &moved,
        "root +0.5 s on the actual 2x flag must advance only its local marker by 1 s"
    );
    let resolved = app(&mut h).project().timeline.resolved_markers();
    assert_eq!(
        resolved.iter().find(|m| m.address == target).unwrap().time,
        Time::from_millis(1_500)
    );
    one_undo_redo(&mut h, &named, &moved, undo);

    let flag = fixture.flag_label(&mut h, &target);
    h.get_by_role_and_label(Role::Button, &flag).click();
    h.run_idle();
    let old_row = fixture.row_label(&mut h, &target);
    let undo = app(&mut h).doc.editor.undo_id();
    set_seconds(&mut h, 9.0);
    let trimmed = changed(&moved, &target, Time::from_seconds(9.0), renamed);
    assert!(
        app(&mut h).root_project() == &trimmed,
        "source point before trim10 remains metadata, never a deleted or clamped marker"
    );
    assert_eq!(app(&mut h).state.markers.selected.as_ref(), Some(&target));
    assert!(
        app(&mut h)
            .project()
            .timeline
            .resolved_markers()
            .iter()
            .all(|marker| marker.address != target)
    );
    assert!(h.query_by_role_and_label(Role::Button, &old_row).is_none());
    assert_eq!(
        h.get_by_role_and_label(Role::TextInput, &name)
            .value()
            .as_deref(),
        Some(renamed)
    );
    assert!(
        !h.get_by_role_and_label(Role::SpinButton, &tr("marker-source-time"))
            .accesskit_node()
            .is_disabled()
    );
    one_undo_redo(&mut h, &moved, &trimmed, undo);

    // The retained address must still drive a real edit back into the visible trim.
    let undo = app(&mut h).doc.editor.undo_id();
    set_seconds(&mut h, 11.0);
    assert!(app(&mut h).root_project() == &moved);
    assert!(
        app(&mut h)
            .project()
            .timeline
            .resolved_markers()
            .iter()
            .any(|marker| marker.address == target && marker.time == Time::from_millis(1_500))
    );
    one_undo_redo(&mut h, &trimmed, &moved, undo);
    assert_eq!(app(&mut h).doc.instance_id(), document);
    assert!(app(&mut h).doc.editor.path().is_empty());
    assert_eq!(
        fixture.marker(&mut h, &fixture.nested),
        (Time::from_seconds(5.0), "Nested marker".to_owned()),
        "equal numeric IDs in a different nested scope must never be edited"
    );
}
