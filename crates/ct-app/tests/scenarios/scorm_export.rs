//! Real delivery controls select SCORM without starting a renderer or editing the project.
use super::*;
use ct_app::{export_delivery::Delivery, export_presets::ExportOptions};
use ct_model::{FrameRate, Project, Time};
use egui::accesskit::Role;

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

fn choose(h: &mut Harness<'static, Option<EditorApp>>, label: &str) {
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
    let project = super::html_export::generated_project();
    let source = directory.path().join("owned-training.ctproj");
    project.save(&source).unwrap();
    let source_bytes = std::fs::read(&source).unwrap();
    app(&mut h).doc = ct_app::document::Document::new(project, None);
    app(&mut h).state.timeline.range = Some((Time::from_millis(100), Time::from_millis(500)));
    let mut dialog = ct_app::ui::export_dialog::ExportDialog::new(app(&mut h));
    dialog.path = directory.path().join("generated-scorm.mp4");
    dialog.options = ExportOptions {
        hardware: false,
        exact_size: Some([64, 64]),
        frame_rate: Some(FrameRate::new(10, 1)),
        ..Default::default()
    };
    app(&mut h).state.export_dialog = Some(dialog);
    settle(&mut h);
    let before = snapshot(&mut h);
    choose(&mut h, "SCORM 1.2 (Preview)");
    let dialog = app(&mut h).state.export_dialog.as_ref().unwrap();
    assert_eq!(dialog.delivery, Delivery::Scorm12);
    assert_eq!(dialog.path, directory.path().join("generated-scorm.zip"));
    assert_eq!(
        dialog.options.range,
        Some((Time::from_millis(100), Time::from_millis(500)))
    );
    assert_eq!(dialog.options.exact_size, Some([64, 64]));
    assert_eq!(dialog.options.frame_rate, Some(FrameRate::new(10, 1)));
    assert_eq!(snapshot(&mut h), before);
    let profile = ct_i18n::tr("export-scorm-profile");
    h.get_by_label(&profile).scroll_to_me();
    settle(&mut h);
    assert!(h.query_by_label(&profile).is_some());
    h.get_by_role_and_label(Role::Button, "Cancel").click();
    settle(&mut h);
    assert!(app(&mut h).state.export_dialog.is_none());
    assert!(app(&mut h).state.export_run.is_none());

    ct_app::ui::batch_export::open(app(&mut h));
    let state = app(&mut h).state.batch_export.as_mut().unwrap();
    state.output_directory = directory.path().to_owned();
    state.add_projects(vec![source.clone()]);
    settle(&mut h);
    choose(&mut h, "SCORM 1.2 (Preview)");
    let state = app(&mut h).state.batch_export.as_ref().unwrap();
    assert_eq!(state.rows.len(), 1);
    assert_eq!(state.rows[0].item.delivery, Delivery::Scorm12);
    assert_eq!(
        state.rows[0].item.output,
        directory.path().join("owned-training.zip")
    );
    assert!(!state.is_running());
    choose(&mut h, "HTML5 package (ZIP)");
    assert_eq!(
        app(&mut h).state.batch_export.as_ref().unwrap().rows[0]
            .item
            .delivery,
        Delivery::Html5
    );
    choose(&mut h, "Video or audio file");
    let state = app(&mut h).state.batch_export.as_ref().unwrap();
    assert_eq!(state.rows[0].item.delivery, Delivery::File);
    assert_eq!(
        state.rows[0].item.output,
        directory.path().join("owned-training.mp4")
    );
    h.get_by_role_and_label(Role::Button, "Close").click();
    settle(&mut h);
    assert!(app(&mut h).state.batch_export.is_none());
    assert_eq!(snapshot(&mut h), before);
    assert_eq!(std::fs::read(&source).unwrap(), source_bytes);
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
    drop(h);
    directory.close().unwrap();
}
