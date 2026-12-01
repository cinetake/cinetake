//! Editing a focused child cannot bypass the containing group's track lock.
use ct_app::{
    EditorApp,
    settings::Settings,
    ui::{markers, stage},
};
use ct_model::{Clip, ClipSource, MarkerAddress, Time};

#[test]
fn nested_locked_group_blocks_new_canvas_and_marker_edits_without_history() {
    let mut app = EditorApp::new(&egui::Context::default(), Settings::default(), None, None);
    let (leaf, inner, outer, marker) = app
        .edit("Fixture", |p| {
            let mut clip = Clip::new(
                Time::ZERO,
                Time::from_seconds(4.0),
                ClipSource::Color([0; 4]),
                Time::ZERO,
                None,
            );
            clip.transform.crop = ct_model::Animatable::constant([0.1, 0.0, 0.0, 0.0]);
            let leaf = p.timeline.insert_clip(0, clip)?;
            let marker = p
                .timeline
                .add_clip_marker(leaf, Time::from_seconds(1.0), "Locked")?;
            let inner = p.timeline.group_clips(&[leaf])?;
            let outer = p.timeline.group_clips(&[inner])?;
            let at = p.timeline.find(outer).unwrap();
            p.timeline.tracks[at.track].locked = true;
            Ok((leaf, inner, outer, marker))
        })
        .unwrap();
    app.doc.editor.focus(vec![outer, inner]);
    app.state.selection = vec![leaf];
    app.state.playhead = Time::from_seconds(1.0);
    let address = MarkerAddress {
        path: Vec::new(),
        clip: Some(leaf),
        id: marker,
    };
    let before = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    assert!(app.is_focused_scope_locked());
    assert!(!app.is_enabled(ct_app::actions::Action::AddMarker));
    assert!(!markers::can_add_clip(&app));
    assert!(!markers::editable(&app, &address));
    assert!(!stage::can_reset_crop(&app));
    markers::change(
        &mut app,
        &address,
        Time::from_seconds(2.0),
        "Changed".into(),
        egui::Id::new("test-marker"),
    );
    markers::remove(&mut app, address);
    markers::add_clip(&mut app);
    stage::reset_crop(&mut app);
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    app.edit_root("Unlock", |p| {
        let at = p.timeline.find(outer).unwrap();
        p.timeline.tracks[at.track].locked = false;
        Ok(())
    });
    assert!(!app.is_focused_scope_locked());
    assert!(markers::can_add_clip(&app));
    assert!(stage::can_reset_crop(&app));
}
