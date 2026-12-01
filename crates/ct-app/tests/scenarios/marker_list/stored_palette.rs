//! A trim-hidden source point remains selected after its visible occurrence disappears.
use super::*;
use ct_app::ui::markers::{self, commands::Command};

const HIDDEN: &str = "Stored behind ancestor trim";

fn chapters(project: &Project) -> Vec<ct_media::Chapter> {
    ct_engine::export::collect_chapters(project, (Time::ZERO, Time::from_seconds(320.0)), |i| {
        format!("Generated {i}")
    })
}

fn stored_selection() -> (Ui, MarkerAddress) {
    let mut h = fresh();
    let fixture = Fixture::install(&mut h, 3);
    let address = fixture.nested.clone();
    assert_eq!(address.clip, Some(fixture.clip));
    assert_eq!(address.id, fixture.markers[0]);
    markers::open(app(&mut h));
    h.run_idle();
    let row = fixture.row_label(&mut h, &address);
    h.get_by_role_and_label(Role::Button, &row).click();
    h.run_idle();
    assert_eq!(app(&mut h).state.markers.selected.as_ref(), Some(&address));
    let old = chapters(app(&mut h).root_project());
    assert!(
        old.iter()
            .any(|c| c.start == fixture.nested_time && c.title == "Nested marker")
    );
    app(&mut h)
        .edit("Move nested source point behind outer trim", |p| {
            // A root clip deliberately shares both IDs. It belongs to a different track.
            let locked = p.timeline.find(fixture.clip).unwrap().track;
            p.timeline.tracks[locked].locked = true;
            p.timeline
                .at_path_mut(&address.path)
                .unwrap()
                .set_clip_marker(
                    address.clip.unwrap(),
                    address.id,
                    Time::from_seconds(1.0),
                    HIDDEN,
                )
        })
        .unwrap();
    h.run_idle();
    assert!(
        app(&mut h)
            .root_project()
            .timeline
            .resolved_markers()
            .iter()
            .all(|m| m.address != address)
    );
    assert!(
        chapters(app(&mut h).root_project())
            .iter()
            .all(|c| !c.title.contains(HIDDEN))
    );
    let field_label = tr("marker-label");
    let field = h.get_by_role_and_label(Role::TextInput, &field_label);
    assert_eq!(field.value().as_deref(), Some(HIDDEN));
    assert!(!field.accesskit_node().is_disabled());
    assert!(
        !h.get_by_role_and_label(Role::Button, &tr("marker-remove"))
            .accesskit_node()
            .is_disabled(),
        "the actual editor still permits removing this stored source point"
    );
    Command::Close.execute(app(&mut h));
    h.run_idle();
    assert!(!app(&mut h).state.markers.open);
    assert_eq!(app(&mut h).state.markers.selected.as_ref(), Some(&address));
    (h, address)
}

fn choose(h: &mut Ui, command: Command) {
    let label = command.label();
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_idle();
    h.event(egui::Event::Text(label.clone()));
    h.run_idle();
    let a = app(h);
    let state = a
        .state
        .palette
        .as_ref()
        .expect("opened real editor palette");
    let entries = ct_app::palette_commands::matches_for(a, &state.query);
    assert_eq!(state.query, label);
    assert_eq!(entries[state.selected].label(), label);
    let row = super::super::palette_canvas_media::palette_row(h, &label);
    assert!(
        !row.accesskit_node().is_disabled(),
        "searched command {label} must share the metadata editor's availability for a trim-hidden point"
    );
    h.key_press(Key::Enter);
    h.run_idle();
    assert!(app(h).state.palette.is_none());
}

#[test]
fn palette_reopens_the_trim_hidden_source_marker_at_its_stored_time() {
    let _guard = UI_SCENARIOS.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, address) = stored_selection();
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let revision = app(&mut h).doc.editor.revision();
    let playhead = app(&mut h).state.playhead;
    choose(&mut h, Command::OpenSelected);
    let a = app(&mut h);
    assert!(a.state.markers.open);
    assert_eq!(a.state.markers.selected.as_ref(), Some(&address));
    assert_eq!(a.state.playhead, playhead);
    assert_eq!(a.root_project(), &before);
    assert_eq!(a.doc.editor.undo_id(), undo);
    assert_eq!(a.doc.editor.revision(), revision);
    let field_label = tr("marker-label");
    let field = h.get_by_role_and_label(Role::TextInput, &field_label);
    assert_eq!(field.value().as_deref(), Some(HIDDEN));
    let time_label = tr("marker-source-time");
    let time = h.get_by_role_and_label(Role::SpinButton, &time_label);
    assert_eq!(time.accesskit_node().numeric_value(), Some(1.0));
}

#[test]
fn palette_removes_only_the_trim_hidden_nested_point_and_undo_restores_it() {
    let _guard = UI_SCENARIOS.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, address) = stored_selection();
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let playhead = app(&mut h).state.playhead;
    let mut expected = before.clone();
    expected
        .timeline
        .at_path_mut(&address.path)
        .unwrap()
        .remove_clip_marker(address.clip.unwrap(), address.id)
        .unwrap();
    let chapters_before = chapters(&before);
    assert!(!chapters_before.is_empty());
    choose(&mut h, Command::RemoveSelected);
    assert_eq!(app(&mut h).root_project(), &expected);
    assert!(app(&mut h).state.markers.selected.is_none());
    assert_eq!(app(&mut h).state.playhead, playhead);
    assert_eq!(chapters(app(&mut h).root_project()), chapters_before);
    let removed = app(&mut h).doc.editor.undo_id();
    assert_ne!(removed, undo);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &expected);
    assert_eq!(app(&mut h).doc.editor.undo_id(), removed);
}
