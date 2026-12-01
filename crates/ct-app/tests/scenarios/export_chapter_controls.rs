//! Actual export-dialog controls and bounded generated-container acceptance.
use super::*;
use ct_app::export_presets::{ExportOptions, ExportPreset, Format};
use ct_model::{Project, Time};
use egui::accesskit::{Role, Toggled};

#[path = "export_chapter_controls/fixture.rs"]
mod fixture;
pub use fixture::Case;

#[path = "export_chapter_controls/output.rs"]
mod output;

pub fn muxed_output() {
    output::run();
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

fn setup(language: Language, case: Case) -> Harness<'static, Option<EditorApp>> {
    let mut h = harness_with_playback(language, ThemeChoice::Dark, false);
    h.run_idle();
    let (project, group) = fixture::project(case);
    project.timeline.validate().unwrap();
    app(&mut h).doc = ct_app::document::Document::new(project, None);
    if let Some(group) = group {
        ct_app::ui::groups::open(app(&mut h), group);
    }
    h.run_idle();
    h
}

fn open(h: &mut Harness<'static, Option<EditorApp>>, directory: &std::path::Path, format: Format) {
    // Use the production dialog constructor, redirecting the destination before
    // its first paint. Only generated files inside this test's directory exist.
    let mut dialog = ct_app::ui::export_dialog::ExportDialog::new(app(h));
    dialog.path = directory.join(format!("generated-chapter-control.{}", format.extension()));
    // Start from Custom so only the checkbox field changes during this test;
    // automatic named-preset customization is a separate existing behavior.
    dialog.options = ExportOptions {
        format,
        preset: ExportPreset::Custom,
        hardware: false,
        ..Default::default()
    };
    if format == Format::Mp4H264 {
        dialog.options.customize();
    }
    app(h).state.export_dialog = Some(dialog);
    h.run_steps(3);
    h.run_idle();
}

fn close(h: &mut Harness<'static, Option<EditorApp>>) {
    // Direct synchronous exports may have created the destination since the last
    // frame. Settle the existing-file warning before locating the Cancel button.
    h.run_idle();
    let label = ct_i18n::tr("dialog-cancel");
    h.get_by_role_and_label(Role::Button, &label).click();
    h.run_idle();
    assert!(app(h).state.export_dialog.is_none());
    assert!(
        app(h).state.export_run.is_none(),
        "this fixture does not start the dialog background worker"
    );
}

pub fn positive(case: Case) {
    let directory = tempfile::tempdir().unwrap();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let mut h = setup(language, case);
        let before = snapshot(&mut h);
        assert!(before.0.timeline.markers.is_empty());
        let resolved = before.0.timeline.resolved_markers();
        assert_eq!(resolved.len(), 1);
        assert_eq!(
            resolved[0].time,
            Time::from_seconds(2.0),
            "literal source/group clock oracle"
        );
        assert_eq!(resolved[0].label, case.title());
        if matches!(case, Case::Nested) {
            assert!(
                !app(&mut h).doc.editor.path().is_empty(),
                "dialog still describes the root composition"
            );
        }
        open(&mut h, directory.path(), Format::Mp4H264);
        assert_eq!(
            snapshot(&mut h),
            before,
            "opening/painting is not a model edit"
        );
        let label = ct_i18n::tr("export-chapters");
        let checkbox = h.get_by_role_and_label(Role::CheckBox, &label);
        assert!(!checkbox.accesskit_node().is_disabled());
        assert_eq!(checkbox.accesskit_node().toggled(), Some(Toggled::True));
        checkbox.scroll_to_me();
        h.run_idle();
        screenshot(
            &mut h,
            &format!("phase13-export-chapters-{}-{suffix}", case.suffix()),
        );
        let options = app(&mut h)
            .state
            .export_dialog
            .as_ref()
            .unwrap()
            .options
            .clone();
        h.get_by_role_and_label(Role::CheckBox, &label).click();
        h.run_idle();
        let mut expected = options.clone();
        expected.chapters = false;
        assert_eq!(
            app(&mut h).state.export_dialog.as_ref().unwrap().options,
            expected
        );
        assert_eq!(
            h.get_by_role_and_label(Role::CheckBox, &label)
                .accesskit_node()
                .toggled(),
            Some(Toggled::False)
        );
        assert_eq!(snapshot(&mut h), before);
        h.get_by_role_and_label(Role::CheckBox, &label).click();
        h.run_idle();
        assert_eq!(
            app(&mut h).state.export_dialog.as_ref().unwrap().options,
            options
        );
        close(&mut h);
        assert_eq!(
            snapshot(&mut h),
            before,
            "Cancel leaves complete project/history unchanged"
        );
        assert_eq!(
            std::fs::read_dir(directory.path()).unwrap().count(),
            0,
            "no generated export file exists"
        );
    }
}

pub fn controls() {
    let directory = tempfile::tempdir().unwrap();
    for (case, format, present) in [
        (Case::Root, Format::Mp4H264, true),
        (Case::None, Format::Mp4H264, false),
        (Case::Trimmed, Format::Mp4H264, false),
        (Case::NestedTrimmed, Format::Mp4H264, false),
        (Case::Root, Format::WebmVp9, false),
    ] {
        let mut h = setup(Language::English, case);
        let before = snapshot(&mut h);
        if matches!(case, Case::Trimmed) {
            assert!(before.0.timeline.has_clip_markers());
            assert!(
                before.0.timeline.resolved_markers().is_empty(),
                "retained metadata outside the clip does not form a chapter"
            );
        }
        if matches!(case, Case::NestedTrimmed) {
            assert!(!app(&mut h).doc.editor.path().is_empty());
            let child_points = app(&mut h).project().timeline.resolved_markers();
            assert_eq!(child_points.len(), 1);
            assert_eq!(child_points[0].time, Time::from_seconds(3.0));
            assert_eq!(child_points[0].label, case.title());
            assert!(
                before.0.timeline.resolved_markers().is_empty(),
                "the focused child has metadata, but the root wrapper trims it out"
            );
        }
        open(&mut h, directory.path(), format);
        let label = ct_i18n::tr("export-chapters");
        assert_eq!(
            h.query_by_role_and_label(Role::CheckBox, &label).is_some(),
            present,
            "{case:?}/{format:?}"
        );
        assert!(
            app(&mut h)
                .state
                .export_dialog
                .as_ref()
                .unwrap()
                .options
                .chapters,
            "hiding a control must preserve the stored option"
        );
        close(&mut h);
        assert_eq!(snapshot(&mut h), before);
    }
}
