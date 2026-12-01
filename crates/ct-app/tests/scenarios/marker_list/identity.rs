use super::*;

pub(super) fn run() {
    let mut h = fresh();
    let fixture = Fixture::install(&mut h, 3);
    let first_address = fixture.address(1);
    let second_address = fixture.address(2);
    ct_app::ui::markers::open_clip(app(&mut h), fixture.clip, fixture.markers[2]);
    h.run_idle();
    let first = fixture.row_label(&mut h, &first_address);
    let second = fixture.row_label(&mut h, &second_address);
    assert!(painted_row(&h, &first).is_some() && painted_row(&h, &second).is_some());
    h.get_by_role_and_label(Role::Button, &second).click();
    h.run_idle();
    assert_eq!(
        app(&mut h).state.markers.selected.as_ref(),
        Some(&second_address)
    );
    let first_id = h
        .get_by_role_and_label(Role::Button, &first)
        .accesskit_node()
        .id();
    let second_id = h
        .get_by_role_and_label(Role::Button, &second)
        .accesskit_node()
        .id();
    assert_ne!(first_id, second_id);
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let source_label = tr("marker-source-time");
    let (target_node, target_tree) = h
        .get_by_role_and_label(Role::SpinButton, &source_label)
        .accesskit_node()
        .locate();
    h.event(egui::Event::AccessKitActionRequest(
        egui::accesskit::ActionRequest {
            target_node,
            target_tree,
            action: egui::accesskit::Action::SetValue,
            data: Some(egui::accesskit::ActionData::NumericValue(10.0)),
        },
    ));
    h.run_idle();
    app(&mut h).finish_live_edit();
    let changed = app(&mut h).root_project().clone();
    let mut expected = before.clone();
    expected
        .timeline
        .set_clip_marker(
            fixture.clip,
            fixture.markers[2],
            Time::from_seconds(10.0),
            "Marker row 002",
        )
        .unwrap();
    assert_eq!(
        changed, expected,
        "actual time edit changes only the selected source point"
    );
    let order = changed
        .timeline
        .resolved_markers()
        .into_iter()
        .map(|m| (m.time, m.address))
        .collect::<Vec<_>>();
    assert_eq!(order[1], (Time::from_seconds(1.0), fixture.address(0)));
    assert_eq!(order[2], (Time::from_seconds(1.0), second_address.clone()));
    assert_eq!(order[3], (Time::from_seconds(2.0), first_address.clone()));
    let moved = fixture.row_label(&mut h, &second_address);
    assert!(painted_row(&h, &moved).is_some() && painted_row(&h, &first).is_some());
    assert_eq!(
        h.get_by_role_and_label(Role::Button, &moved)
            .accesskit_node()
            .id(),
        second_id,
        "a marker row keeps its runtime identity when its sorted index changes"
    );
    assert_eq!(
        h.get_by_role_and_label(Role::Button, &first)
            .accesskit_node()
            .id(),
        first_id,
        "the displaced marker keeps its own runtime identity"
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(
        app(&mut h).doc.editor.undo_id(),
        undo,
        "time gesture adds exactly one Undo"
    );
    assert_eq!(
        h.get_by_role_and_label(Role::Button, &second)
            .accesskit_node()
            .id(),
        second_id
    );
    assert_eq!(
        h.get_by_role_and_label(Role::Button, &first)
            .accesskit_node()
            .id(),
        first_id
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &changed);
    assert_eq!(
        h.get_by_role_and_label(Role::Button, &moved)
            .accesskit_node()
            .id(),
        second_id
    );
    assert_eq!(
        h.get_by_role_and_label(Role::Button, &first)
            .accesskit_node()
            .id(),
        first_id
    );
}
