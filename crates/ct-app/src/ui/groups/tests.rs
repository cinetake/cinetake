use super::*;
use crate::document::Document;
use crate::settings::Settings;
use ct_model::{Clip, Project, Speed};

fn fixture() -> (EditorApp, ClipId) {
    let mut p = Project::default();
    let id = p
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::from_seconds(3.0),
                Time::from_seconds(4.0),
                ClipSource::Color([50, 120, 220, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let mut app = EditorApp::new(
        &egui::Context::default(),
        Settings {
            language: Some(ct_i18n::Language::English),
            ..Settings::default()
        },
        None,
        None,
    );
    app.doc = Document::new(p, None);
    app.state.selection = vec![id];
    (app, id)
}

#[test]
fn grouping_navigation_and_child_edit_have_only_command_history() {
    let (mut app, _) = fixture();
    let original = app.root_project().clone();
    group_selection(&mut app);
    let group = selected(&app).unwrap();
    let grouped = app.root_project().clone();
    app.state.playhead = Time::from_seconds(4.0);
    open(&mut app, group);
    assert_eq!(app.doc.editor.undo_label(), Some("Group clips"));
    assert_eq!(app.state.playhead, Time::ZERO);
    let child = app
        .project()
        .timeline
        .tracks
        .iter()
        .flat_map(|t| &t.clips)
        .next()
        .unwrap()
        .id;
    app.edit_clip_live("Move child", child, |c| {
        c.transform.position.value = [30.0, 20.0]
    });
    app.finish_live_edit();
    let edited = app.root_project().clone();
    navigate(&mut app, Vec::new());
    assert_eq!(app.state.playhead, Time::from_seconds(4.0));
    assert_eq!(app.state.selection, [group]);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &grouped);
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &edited);
    assert!(app.doc.editor.undo());
    open(&mut app, group);
    assert!(app.doc.editor.undo());
    sync(&mut app);
    assert!(app.doc.editor.path().is_empty());
    assert_eq!(app.root_project(), &original);
    assert!(!app.doc.editor.can_undo());
}

#[test]
fn range_history_updates_the_inactive_group_tab() {
    let (mut app, _) = fixture();
    group_selection(&mut app);
    let group = selected(&app).unwrap();
    open(&mut app, group);
    app.state.timeline.range = Some((Time::ZERO, Time::from_seconds(4.0)));
    crate::ui::speed::speed_of_range(&mut app, Speed::from_factor(2.0));
    assert_eq!(
        app.state.timeline.range,
        Some((Time::ZERO, Time::from_seconds(2.0)))
    );
    let step = app.doc.editor.undo_id();
    navigate(&mut app, Vec::new());
    assert!(app.doc.editor.undo());
    crate::ui::speed::range_after_history(&mut app, step, false);
    open(&mut app, group);
    assert_eq!(
        app.state.timeline.range,
        Some((Time::ZERO, Time::from_seconds(4.0)))
    );
    navigate(&mut app, Vec::new());
    assert!(app.doc.editor.redo());
    crate::ui::speed::range_after_history(&mut app, step, true);
    open(&mut app, group);
    assert_eq!(
        app.state.timeline.range,
        Some((Time::ZERO, Time::from_seconds(2.0)))
    );
}

#[test]
fn local_frame_time_maps_through_trimmed_and_retimed_groups() {
    let (mut app, _) = fixture();
    group_selection(&mut app);
    let group = selected(&app).unwrap();
    app.edit("Retimed group", |p| {
        p.timeline
            .set_speed(&[group], Speed::from_factor(2.0), None)
    });
    open(&mut app, group);
    assert_eq!(
        root_time(&app, Time::from_seconds(1.0)),
        Time::from_seconds(3.5)
    );
    assert_eq!(root_time(&app, Time::ZERO), Time::from_seconds(3.0));
}

#[path = "tests/name_padding.rs"]
mod name_padding;
