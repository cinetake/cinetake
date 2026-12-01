//! Actual Start dispatch for a mixed File/HTML queue on owned generated projects.
use super::*;
use ct_app::batch_export::Outcome;
use ct_app::export_presets::ExportOptions;
use ct_app::ui::batch_export;
use ct_engine::captions::CaptionExport;
use ct_model::{FrameRate, Project, Time, captions::CaptionFade};
use egui::accesskit::Role;

#[path = "native_delivery/outputs.rs"]
mod outputs;

fn choose(h: &mut Harness<'static, Option<EditorApp>>, field: &str, value: &str) {
    h.get_by_role_and_label(Role::ComboBox, field)
        .scroll_to_me();
    settle(h);
    h.get_by_role_and_label(Role::ComboBox, field).click();
    settle(h);
    h.get_by_role_and_label(Role::Button, value).scroll_to_me();
    settle(h);
    h.get_by_role_and_label(Role::Button, value).click();
    settle(h);
}

#[derive(Debug, PartialEq)]
struct Snapshot {
    project: Project,
    revision: u64,
    undo: Option<u64>,
    redo: Option<u64>,
    dirty: bool,
    range: Option<(Time, Time)>,
}

fn snapshot(h: &mut Harness<'static, Option<EditorApp>>) -> Snapshot {
    let a = app(h);
    Snapshot {
        project: a.root_project().clone(),
        revision: a.doc.editor.revision(),
        undo: a.doc.editor.undo_id(),
        redo: a.doc.editor.redo_id(),
        dirty: a.doc.is_dirty(),
        range: a.state.timeline.range,
    }
}

#[test]
fn actual_batch_start_publishes_file_and_localized_soft_html_without_editor_changes() {
    let _serial = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    for (language, suffix, captions, contents, fallback) in [
        (
            Language::English,
            "en",
            "Captions",
            "Table of contents",
            "Chapter 2",
        ),
        (
            Language::German,
            "de",
            "Untertitel",
            "Inhaltsverzeichnis",
            "Kapitel 2",
        ),
        (Language::Russian, "ru", "Субтитры", "Оглавление", "Глава 2"),
    ] {
        let folder = directory.path().join(suffix);
        std::fs::create_dir(&folder).unwrap();
        // One fixture owner, shared with the existing single-export GUI checks.
        let mut source = super::super::html_export::generated_project();
        source.timeline.add_marker(Time::from_millis(400), "");
        let cue = source.timeline.captions.add(
            Time::from_millis(150),
            Time::from_millis(450),
            "Queue <literal> & Б".into(),
        );
        source.timeline.captions.cue_mut(cue).unwrap().fade =
            Some(CaptionFade::preset(Time::from_millis(300)));
        let sources = [
            folder.join("Ordinary.ctproj"),
            folder.join("Browser.ctproj"),
        ];
        for path in &sources {
            source.save(path).unwrap();
        }
        let original_bytes = sources.map(|path| (path.clone(), std::fs::read(path).unwrap()));
        let mut h = harness_with_playback(language, ThemeChoice::Dark, false);
        settle(&mut h);
        // The saved queue projects, not the active editor or its range, own export.
        app(&mut h).state.timeline.range = Some((Time::from_millis(100), Time::from_millis(200)));
        let before = snapshot(&mut h);
        batch_export::open(app(&mut h));
        let state = app(&mut h).state.batch_export.as_mut().unwrap();
        state.output_directory = folder.clone();
        state.add_projects(
            original_bytes
                .iter()
                .map(|(path, _)| path.clone())
                .collect(),
        );
        for row in &mut state.rows {
            row.item.options = ExportOptions {
                hardware: false,
                exact_size: Some([64, 64]),
                frame_rate: Some(FrameRate::new(10, 1)),
                captions: CaptionExport::Off,
                ..Default::default()
            };
            row.item.options.customize();
            row.item.options.custom.audio = None;
        }
        settle(&mut h);
        h.get_by_role_and_label(Role::Button, "Browser.ctproj")
            .click();
        settle(&mut h);
        choose(
            &mut h,
            &ct_i18n::tr("export-delivery"),
            &ct_i18n::tr("export-delivery-html"),
        );
        screenshot(&mut h, &format!("phase13-batch-html-delivery-{suffix}"));
        choose(
            &mut h,
            &ct_i18n::tr("export-captions-mode"),
            &ct_i18n::tr("export-html-captions-soft"),
        );
        let state = app(&mut h).state.batch_export.as_ref().unwrap();
        assert_eq!(state.rows[0].item.output, folder.join("Ordinary.mp4"));
        assert_eq!(state.rows[0].item.options.captions, CaptionExport::Off);
        assert_eq!(state.rows[1].item.output, folder.join("Browser.zip"));
        assert_eq!(state.rows[1].item.options.captions, CaptionExport::Soft);
        assert_eq!(snapshot(&mut h), before);
        let hint = ct_i18n::tr("export-html-caption-hint");
        h.get_by_label(&hint).scroll_to_me();
        settle(&mut h);
        screenshot(&mut h, &format!("phase13-batch-html-{suffix}"));

        let start = ct_i18n::tr("batch-start");
        h.get_by_role_and_label(Role::Button, &start).scroll_to_me();
        settle(&mut h);
        h.get_by_role_and_label(Role::Button, &start).click();
        // Deliver the click, but an active export is expected to keep repainting.
        // Check quiescence only after the existing bounded completion wait.
        h.run_steps(3);
        run_until(&mut h, |a| {
            a.state
                .batch_export
                .as_ref()
                .is_some_and(|state| !state.is_running())
        });
        h.run_idle();
        let state = app(&mut h).state.batch_export.as_ref().unwrap();
        assert!(
            state
                .rows
                .iter()
                .all(|row| row.outcome == Some(Outcome::Completed))
        );
        assert!(!state.rows[0].caption_animation_omitted);
        assert!(state.rows[1].caption_animation_omitted);
        assert_eq!(snapshot(&mut h), before);
        outputs::verify(&folder, suffix, captions, contents, fallback);
        for (path, bytes) in original_bytes {
            assert_eq!(std::fs::read(path).unwrap(), bytes);
        }
        let mut names: Vec<_> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        names.sort();
        let mut expected: Vec<std::ffi::OsString> = [
            "Ordinary.ctproj",
            "Browser.ctproj",
            "Ordinary.mp4",
            "Browser.zip",
            "inner.mp4",
        ]
        .map(Into::into)
        .into();
        expected.sort();
        assert_eq!(
            names, expected,
            "only sources, final outputs and owned decoded-video input remain"
        );
        h.get_by_role_and_label(Role::Button, &ct_i18n::tr("batch-close"))
            .click();
        settle(&mut h);
        assert!(app(&mut h).state.batch_export.is_none());
        drop(h);
    }
    ct_i18n::set_language(Language::English);
    directory.close().unwrap();
}
