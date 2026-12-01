use super::{fixture::*, *};

#[test]
fn cancelling_actual_scoped_gesture_replaces_intermediate_snapshot() {
    let (_, mut app, id, _) = fixture();
    let before = app.root_project().clone();
    let original = get(&mut app, id).unwrap();
    let epoch = app.doc.editor.identity_epoch();
    let gesture = app.doc.editor.begin_gesture("Cancelled inspector gesture");
    app.doc
        .editor
        .apply_untracked(|p| change_name(p, id, "Intermediate cancelled value"));
    let intermediate = get(&mut app, id).unwrap();
    assert_eq!(
        intermediate.name.as_deref(),
        Some("Intermediate cancelled value")
    );
    assert!(!Arc::ptr_eq(&original, &intermediate));
    app.doc.editor.cancel_gesture(gesture);
    assert!(app.root_project() == &before);
    assert!(app.doc.editor.identity_epoch() > epoch);
    assert!(!app.doc.editor.can_undo() && !app.doc.editor.can_redo());
    let restored = get(&mut app, id).unwrap();
    assert_eq!(restored.as_ref(), original.as_ref());
    assert!(!Arc::ptr_eq(&restored, &original));
    assert!(!Arc::ptr_eq(&restored, &intermediate));
    assert_eq!(
        intermediate.name.as_deref(),
        Some("Intermediate cancelled value"),
        "an old reader remains immutable even when the model cancels the gesture"
    );
}

#[test]
fn queued_toggle_properties_retires_after_same_single_app_pass() {
    let (ctx, mut app, id, _) = fixture();
    app_frame(&ctx, &mut app);
    let before = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    let held = get(&mut app, id).unwrap();
    let weak = Arc::downgrade(&held);
    drop(held);
    assert!(app.settings.show_properties);
    // A second egui pass would invoke the next entry hook and mask a missing
    // post-command retirement. This test intentionally permits exactly one pass.
    ctx.options_mut(|options| options.max_passes = 1.try_into().unwrap());
    app.state.run(crate::actions::Action::ToggleProperties);
    let mut calls = 0;
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1200.0, 1000.0),
            )),
            ..Default::default()
        },
        |ui| {
            calls += 1;
            app.show(ui);
        },
    );
    output.textures_delta.clear();
    assert_eq!(
        calls, 1,
        "end-of-pass ownership must not be repaired by another UI pass"
    );
    assert!(
        !app.settings.show_properties,
        "the actual queued command must execute"
    );
    assert!(
        weak.upgrade().is_none(),
        "queued Hide must retire before show returns, without a subsequent get or frame"
    );
    assert!(app.root_project() == &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
}
