use super::*;

// Edit the literal expected model without calling marker mutation/clock helpers.
pub(super) fn changed(
    project: &Project,
    address: &MarkerAddress,
    time: Time,
    label: &str,
) -> Project {
    let mut expected = project.clone();
    let timeline = expected.timeline.at_path_mut(&address.path).unwrap();
    let place = timeline.find(address.clip.unwrap()).unwrap();
    let markers = &mut timeline.tracks[place.track].clips[place.index].markers;
    let marker = markers
        .iter_mut()
        .find(|marker| marker.id == address.id)
        .unwrap();
    marker.source_time = time;
    marker.label = label.to_owned();
    markers.sort_by_key(|marker| (marker.source_time, marker.id));
    expected.timeline.validate().unwrap();
    expected
}

pub(super) fn one_undo_redo(h: &mut Ui, before: &Project, after: &Project, prior: Option<u64>) {
    let edited = app(h).doc.editor.undo_id();
    assert_ne!(edited, prior, "one actual edit must add history");
    app(h).state.run(Action::Undo);
    h.run_idle();
    assert!(
        app(h).root_project() == before,
        "one Undo restores the complete prior project"
    );
    assert_eq!(app(h).doc.editor.undo_id(), prior);
    assert_eq!(app(h).doc.editor.redo_id(), edited);
    app(h).state.run(Action::Redo);
    h.run_idle();
    assert!(
        app(h).root_project() == after,
        "one Redo restores the exact edit"
    );
    assert_eq!(app(h).doc.editor.undo_id(), edited);
}

pub(super) fn set_seconds(h: &mut Ui, value: f64) {
    let label = tr("marker-source-time");
    let (target_node, target_tree) = h
        .get_by_role_and_label(Role::SpinButton, &label)
        .accesskit_node()
        .locate();
    h.event(egui::Event::AccessKitActionRequest(
        egui::accesskit::ActionRequest {
            target_node,
            target_tree,
            action: egui::accesskit::Action::SetValue,
            data: Some(egui::accesskit::ActionData::NumericValue(value)),
        },
    ));
    h.run_idle();
    app(h).finish_live_edit();
}
