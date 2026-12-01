//! Missing batch delivery control: no export, devices or new runtime API needed.
use super::*;
use ct_app::ui::batch_export;
use ct_model::{Clip, ClipSource, Project, Time};
use egui::accesskit::Role;
use std::path::Path;

fn generated_sources(directory: &Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    ["One", "Two"]
        .into_iter()
        .map(|name| {
            // Same owned model-only fixture shape as the existing batch flow.
            let mut project = Project::default();
            project.settings.canvas = [160, 90];
            project
                .timeline
                .insert_clip(
                    0,
                    Clip::new(
                        Time::ZERO,
                        Time::from_millis(200),
                        ClipSource::Color([100, 0, 0, 255]),
                        Time::ZERO,
                        None,
                    ),
                )
                .unwrap();
            let path = directory.join(format!("{name}.ctproj"));
            project.save(&path).unwrap();
            let bytes = std::fs::read(&path).unwrap();
            (path, bytes)
        })
        .collect()
}

fn select_row(h: &mut Harness<'static, Option<EditorApp>>, label: &str) {
    h.get_by_role_and_label(Role::Button, label).scroll_to_me();
    settle(h);
    h.get_by_role_and_label(Role::Button, label).click();
    settle(h);
}

#[test]
fn batch_delivery_is_visible_and_independent_per_row_without_editing_projects() {
    let _serial = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let sources = generated_sources(directory.path());
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    settle(&mut h);
    let before = app(&mut h).root_project().clone();
    let revision = app(&mut h).doc.editor.revision();
    let undo = app(&mut h).doc.editor.undo_id();
    let redo = app(&mut h).doc.editor.redo_id();
    let dirty = app(&mut h).doc.is_dirty();
    batch_export::open(app(&mut h));
    let state = app(&mut h).state.batch_export.as_mut().unwrap();
    state.output_directory = directory.path().to_owned();
    state.add_projects(sources.iter().map(|(path, _)| path.clone()).collect());
    settle(&mut h);
    select_row(&mut h, "Two.ctproj");
    let state = app(&mut h).state.batch_export.as_ref().unwrap();
    assert_eq!(state.selected, Some(1));
    assert!(!state.is_running());
    let original_options: Vec<_> = state
        .rows
        .iter()
        .map(|row| row.item.options.clone())
        .collect();
    assert_eq!(state.rows[0].item.output, directory.path().join("One.mp4"));
    assert_eq!(state.rows[1].item.output, directory.path().join("Two.mp4"));

    // This assertion is the intended executable old-code RED, after real queue
    // selection and ordinary-file controls have succeeded. No new Item field.
    assert!(
        h.query_by_role_and_label(Role::ComboBox, "Delivery")
            .is_some(),
        "the selected batch row must expose the existing File/HTML delivery choice"
    );
    h.get_by_role_and_label(Role::ComboBox, "Delivery")
        .scroll_to_me();
    settle(&mut h);
    assert_eq!(
        h.get_by_role_and_label(Role::ComboBox, "Delivery")
            .value()
            .as_deref(),
        Some("Video or audio file")
    );
    h.get_by_role_and_label(Role::ComboBox, "Delivery").click();
    settle(&mut h);
    h.get_by_role_and_label(Role::Button, "HTML5 package (ZIP)")
        .scroll_to_me();
    settle(&mut h);
    h.get_by_role_and_label(Role::Button, "HTML5 package (ZIP)")
        .click();
    settle(&mut h);
    let state = app(&mut h).state.batch_export.as_ref().unwrap();
    assert_eq!(state.rows[0].item.output, directory.path().join("One.mp4"));
    assert_eq!(state.rows[1].item.output, directory.path().join("Two.zip"));
    assert_eq!(
        state
            .rows
            .iter()
            .map(|row| row.item.options.clone())
            .collect::<Vec<_>>(),
        original_options,
        "delivery selection must not silently rewrite independent media options"
    );
    assert!(
        h.query_by_role_and_label(Role::CheckBox, "Include table of contents")
            .is_some()
    );

    for (name, value) in [
        ("One.ctproj", "Video or audio file"),
        ("Two.ctproj", "HTML5 package (ZIP)"),
    ] {
        select_row(&mut h, name);
        assert_eq!(
            h.get_by_role_and_label(Role::ComboBox, "Delivery")
                .value()
                .as_deref(),
            Some(value),
            "delivery belongs to its queue row across selection changes"
        );
    }
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.revision(), revision);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    assert_eq!(app(&mut h).doc.editor.redo_id(), redo);
    assert_eq!(app(&mut h).doc.is_dirty(), dirty);
    assert!(
        !app(&mut h)
            .state
            .batch_export
            .as_ref()
            .unwrap()
            .is_running()
    );
    for (path, bytes) in sources {
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 2);
    h.get_by_role_and_label(Role::Button, "Close")
        .scroll_to_me();
    settle(&mut h);
    h.get_by_role_and_label(Role::Button, "Close").click();
    settle(&mut h);
    assert!(app(&mut h).state.batch_export.is_none());
    drop(h);
    directory.close().unwrap();
}
