//! Counterprobes for explicit contextual targets and project history boundaries.
use ct_app::{
    EditorApp,
    document::Document,
    palette_commands::{self, Command},
    settings::Settings,
    ui,
};
use ct_model::{Annotation, ClipId, Time, motion::MotionPath};
use std::sync::Mutex;
static LANGUAGE: Mutex<()> = Mutex::new(());

fn editor() -> (egui::Context, EditorApp, ClipId) {
    let ctx = egui::Context::default();
    let mut app = EditorApp::new(
        &ctx,
        Settings {
            language: Some(ct_i18n::Language::English),
            ..Settings::default()
        },
        None,
        None,
    );
    let id = app
        .add_annotation(Annotation::text("Target"), Some(0), Time::ZERO)
        .unwrap();
    app.state.selection = vec![id];
    (ctx, app, id)
}

#[test]
fn selected_caption_deletion_has_identical_history_and_never_removes_another_cue() {
    let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
    let (ctx, mut app, _) = editor();
    let id = app
        .edit("Captions", |p| {
            let id = p
                .timeline
                .captions
                .add(Time::ZERO, Time::from_seconds(1.0), "First".into());
            p.timeline.captions.add(
                Time::from_seconds(1.0),
                Time::from_seconds(2.0),
                "Second".into(),
            );
            Ok(id)
        })
        .unwrap();
    app.state.timeline.captions.selected = Some(id);
    let before = app.root_project().clone();
    let history = app.doc.editor.undo_id();
    let command = Command::Caption(ui::captions::commands::Command::Delete);
    assert!(command.enabled(&app));
    command.execute(&mut app, &ctx);
    assert_eq!(app.project().timeline.captions.cues.len(), 1);
    assert_eq!(app.project().timeline.captions.cues[0].text, "Second");
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), history);
    app.state.timeline.captions.selected = Some(id);
    app.edit("Lock enclosing group", |p| {
        p.timeline.tracks[0].locked = true;
        Ok(())
    });
    // Captions belong to the composition, not to a locally locked picture track.
    assert!(command.enabled(&app));
}

#[test]
fn path_point_targets_reject_reorder_navigation_and_reused_document_ids() {
    let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
    let (_, mut app, id) = editor();
    app.edit("Path", |p| {
        let at = p.timeline.find(id).unwrap();
        p.timeline.tracks[at.track].clips[at.index]
            .transform
            .motion_path = Some(MotionPath::new(
            vec![[0.0, 0.0], [10.0, 20.0], [50.0, 30.0]],
            Time::from_seconds(1.0),
        ));
        Ok(())
    })
    .unwrap();
    let old = ui::motion_canvas::commands::RemovePoint::for_selection(&app)[1];
    let before = app.root_project().clone();
    let history = app.doc.editor.undo_id();
    old.execute(&mut app);
    assert_eq!(
        app.project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .motion_path
            .as_ref()
            .unwrap()
            .points,
        vec![[0.0, 0.0], [50.0, 30.0]]
    );
    assert!(app.doc.editor.undo());
    assert_eq!(app.project(), &before);
    assert_eq!(app.doc.editor.undo_id(), history);
    assert!(!old.enabled(&app));
    let target = ui::motion_canvas::commands::RemovePoint::for_selection(&app)[1];
    app.doc = Document::new(before.clone(), None);
    assert!(!target.enabled(&app));
    target.execute(&mut app);
    assert_eq!(app.project(), &before);
    let target = ui::motion_canvas::commands::RemovePoint::for_selection(&app)[1];
    ui::groups::group_selection(&mut app);
    let group = app.state.selection[0];
    ui::groups::open(&mut app, group);
    assert!(!target.enabled(&app));
}

#[test]
fn favorites_keep_settings_and_project_undo_separate_and_reject_shifted_rows() {
    let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
    let (_, mut app, _) = editor();
    let original = app.project().clone();
    let history = app.doc.editor.undo_id();
    let save = ui::annotations::commands::Command::SaveFavorite;
    save.execute(&mut app);
    save.execute(&mut app);
    assert_eq!(app.settings.favorite_annotations.len(), 2);
    assert_eq!(app.project(), &original);
    assert_eq!(app.doc.editor.undo_id(), history);
    let first = ui::annotations::commands::FavoriteCommand::for_index(&app, 0, true).unwrap();
    let second = ui::annotations::commands::FavoriteCommand::for_index(&app, 1, true).unwrap();
    first.execute(&mut app);
    assert!(!second.enabled(&app));
    second.execute(&mut app);
    assert_eq!(app.settings.favorite_annotations.len(), 1);
    let insert = ui::annotations::commands::FavoriteCommand::for_index(&app, 0, false).unwrap();
    insert.execute(&mut app);
    assert_ne!(app.project(), &original);
    assert!(app.doc.editor.undo());
    assert_eq!(app.project(), &original);
    assert_eq!(app.settings.favorite_annotations.len(), 1);
    let stale = ui::annotations::commands::FavoriteCommand::for_index(&app, 0, true).unwrap();
    app.doc = Document::new(original, None);
    assert!(!stale.enabled(&app));
}

#[test]
fn closing_a_group_tab_restores_parent_selection_without_creating_an_undo() {
    let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
    let (ctx, mut app, _) = editor();
    ui::groups::group_selection(&mut app);
    let group = app.state.selection[0];
    ui::groups::open(&mut app, group);
    let entries = ui::groups::commands::TabCommand::all(&app);
    assert_eq!(entries.len(), 2);
    let project = app.root_project().clone();
    let history = app.doc.editor.undo_id();
    Command::Group(ui::groups::commands::Command::CloseCurrent).execute(&mut app, &ctx);
    assert!(app.doc.editor.path().is_empty());
    assert_eq!(app.state.selection, vec![group]);
    assert!(ui::groups::commands::TabCommand::all(&app).is_empty());
    assert_eq!(app.root_project(), &project);
    assert_eq!(app.doc.editor.undo_id(), history);
    assert!(entries.iter().all(|entry| !entry.enabled(&app)));
}

#[test]
fn language_and_clear_selection_commands_change_only_workspace_state() {
    let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
    let (ctx, mut app, _) = editor();
    let project = app.project().clone();
    let history = app.doc.editor.undo_id();
    Command::Menu(ui::menu_bar::commands::Command::Language(Some(
        ct_i18n::Language::German,
    )))
    .execute(&mut app, &ctx);
    assert_eq!(app.settings.language, Some(ct_i18n::Language::German));
    Command::Menu(ui::menu_bar::commands::Command::ClearSelection).execute(&mut app, &ctx);
    assert!(app.state.selection.is_empty());
    assert_eq!(app.project(), &project);
    assert_eq!(app.doc.editor.undo_id(), history);
    assert!(
        palette_commands::all_for(&app)
            .iter()
            .any(|entry| entry.label().contains("Sprache"))
    );
    ct_i18n::set_language(ct_i18n::Language::English);
}
