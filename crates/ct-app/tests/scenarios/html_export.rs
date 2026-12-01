//! Actual HTML delivery controls use runtime options and leave the document alone.
use super::*;
use ct_app::export_presets::{ExportOptions, ExportPreset};
use ct_model::{Clip, ClipSource, FrameRate, Project, Time};
use egui::accesskit::{Role, Toggled};

fn settle(h: &mut Harness<'static, Option<EditorApp>>) {
    h.run_steps(3);
    h.run_idle();
}

fn snapshot(
    h: &mut Harness<'static, Option<EditorApp>>,
) -> (Project, u64, Option<u64>, Option<u64>, bool) {
    let a = app(h);
    (
        a.root_project().clone(),
        a.doc.editor.revision(),
        a.doc.editor.undo_id(),
        a.doc.editor.redo_id(),
        a.doc.is_dirty(),
    )
}

fn choose_delivery(h: &mut Harness<'static, Option<EditorApp>>, label: &str) {
    h.get_by_role_and_label(Role::ComboBox, "Delivery")
        .scroll_to_me();
    settle(h);
    h.get_by_role_and_label(Role::ComboBox, "Delivery").click();
    settle(h);
    h.get_by_role_and_label(Role::Button, label).scroll_to_me();
    settle(h);
    h.get_by_role_and_label(Role::Button, label).click();
    settle(h);
}

pub fn controls() {
    let directory = tempfile::tempdir().unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    settle(&mut h);
    let mut project = Project::default();
    project.settings.canvas = [64, 64];
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Color([22, 85, 141, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project
        .timeline
        .add_marker(Time::from_seconds(1.0), "Chapter <one> & two");
    app(&mut h).doc = ct_app::document::Document::new(project, None);
    app(&mut h).state.timeline.range = Some((Time::from_millis(500), Time::from_millis(1500)));
    let mut dialog = ct_app::ui::export_dialog::ExportDialog::new(app(&mut h));
    dialog.path = directory.path().join("generated-delivery.mp4");
    dialog.options = ExportOptions {
        hardware: false,
        fast_start: true,
        preset: ExportPreset::Custom,
        exact_size: Some([64, 64]),
        frame_rate: Some(FrameRate::new(10, 1)),
        ..Default::default()
    };
    dialog.options.customize();
    dialog.options.custom.audio = None;
    app(&mut h).state.export_dialog = Some(dialog);
    settle(&mut h);
    let before = snapshot(&mut h);

    // This lookup is the intended missing-control RED on the unchanged editor.
    choose_delivery(&mut h, "HTML5 package (ZIP)");
    let options = app(&mut h).state.export_dialog.as_ref().unwrap();
    assert_eq!(
        options.path,
        directory.path().join("generated-delivery.zip")
    );
    assert_eq!(
        options.options.range,
        Some((Time::from_millis(500), Time::from_millis(1500)))
    );
    assert_eq!(options.options.exact_size, Some([64, 64]));
    assert_eq!(options.options.frame_rate, Some(FrameRate::new(10, 1)));
    assert_eq!(snapshot(&mut h), before);
    let label = "Include table of contents";
    h.get_by_role_and_label(Role::CheckBox, label)
        .scroll_to_me();
    settle(&mut h);
    assert_eq!(
        h.get_by_role_and_label(Role::CheckBox, label)
            .accesskit_node()
            .toggled(),
        Some(Toggled::True)
    );
    h.get_by_role_and_label(Role::CheckBox, label).click();
    settle(&mut h);
    assert!(
        !app(&mut h)
            .state
            .export_dialog
            .as_ref()
            .unwrap()
            .options
            .chapters
    );
    assert_eq!(snapshot(&mut h), before);
    choose_delivery(&mut h, "Video or audio file");
    assert_eq!(
        app(&mut h).state.export_dialog.as_ref().unwrap().path,
        directory.path().join("generated-delivery.mp4")
    );
    assert_eq!(
        h.get_by_role_and_label(Role::CheckBox, "Markers as chapters")
            .accesskit_node()
            .toggled(),
        Some(Toggled::False)
    );
    assert!(h.query_by_role_and_label(Role::CheckBox, label).is_none());
    h.get_by_role_and_label(Role::Button, "Cancel").click();
    settle(&mut h);
    assert!(app(&mut h).state.export_dialog.is_none());
    assert!(app(&mut h).state.export_run.is_none());
    assert_eq!(snapshot(&mut h), before);
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
    drop(h);
    directory.close().unwrap();
}

#[path = "html_export/native.rs"]
mod native;

pub fn invalid_profile() {
    native::invalid_profile();
}
pub fn packages() {
    native::packages();
}

pub fn captions() {
    native::captions();
}

/// Shared model-only fixture for single and queued HTML GUI exports.
pub(super) fn generated_project() -> Project {
    let mut project = Project::default();
    project.settings.canvas = [64, 64];
    project.settings.frame_rate = FrameRate::new(10, 1);
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(600),
                ClipSource::Color([22, 85, 141, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project
        .timeline
        .add_marker(Time::from_millis(200), "<chapter> & Б");
    project
}
