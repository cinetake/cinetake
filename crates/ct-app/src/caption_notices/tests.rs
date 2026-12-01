use super::*;
use crate::app::EditorApp;
use crate::document::Document;
use ct_model::{Time, captions::CaptionFade};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

fn project() -> Project {
    let mut project = Project::default();
    let id =
        project
            .timeline
            .captions
            .add(Time::from_millis(100), Time::from_millis(500), "cue".into());
    project.timeline.captions.cue_mut(id).unwrap().fade =
        Some(CaptionFade::preset(Time::from_millis(400)));
    project
}

#[test]
fn actual_caption_file_writer_keeps_original_bytes_and_reports_nonblocking_notice() {
    let directory = tempfile::tempdir().unwrap();
    let ctx = egui::Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    for (format, source, extension) in [
        (
            CaptionFormat::Srt,
            "\u{feff}00:00:00,100 --> 00:00:00,500\r\noriginal\r\n",
            "srt",
        ),
        (
            CaptionFormat::WebVtt,
            "WEBVTT\r\n\r\ncue\r\n00:00.100 --> 00:00.500 line:90%\r\noriginal\r\n",
            "vtt",
        ),
    ] {
        let mut project = Project::default();
        project.timeline.captions = CaptionTrack::parse(source, format).unwrap();
        project.timeline.captions.cues[0].fade = Some(CaptionFade::preset(Time::from_millis(400)));
        app.doc = Document::new(project.clone(), None);
        app.state.notice = None;
        let path = directory.path().join(format!("captions.{extension}"));
        export_file(&mut app, format, &path);
        assert_eq!(std::fs::read(&path).unwrap(), source.as_bytes());
        let notice = app
            .state
            .notice
            .as_ref()
            .expect("successful static output explains animation loss");
        assert_eq!(notice.text, ct_i18n::tr(KEY));
        assert!(!notice.is_error);
        assert_eq!(app.root_project(), &project);
        assert!(!app.doc.editor.can_undo());
        app.state.notice = None;
        export_file(&mut app, format, directory.path());
        assert!(app.state.notice.as_ref().unwrap().is_error);
        assert_ne!(app.state.notice.as_ref().unwrap().text, ct_i18n::tr(KEY));
        assert_eq!(std::fs::read(&path).unwrap(), source.as_bytes());
    }
}

#[test]
fn static_file_control_and_root_export_modes_do_not_warn_unnecessarily() {
    let directory = tempfile::tempdir().unwrap();
    let ctx = egui::Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    let mut static_project = project();
    static_project.timeline.captions.cues[0].fade = None;
    app.doc = Document::new(static_project, None);
    export_file(
        &mut app,
        CaptionFormat::Srt,
        &directory.path().join("static.srt"),
    );
    assert!(app.state.notice.is_none());
    for mode in CaptionExport::ALL {
        let options = crate::export_presets::ExportOptions {
            format: crate::export_presets::Format::MkvH264,
            captions: mode,
            hardware: false,
            ..Default::default()
        };
        let p = project();
        let mut job =
            crate::export_presets::build_job(&p, &options, directory.path().join("out.mkv"))
                .unwrap();
        assert_eq!(
            for_export(&p, &job),
            matches!(mode, CaptionExport::Soft | CaptionExport::Ass)
        );
        job.range = (Time::from_millis(500), Time::from_millis(700));
        assert!(!for_export(&p, &job));
    }
}

#[test]
fn actual_export_dialog_hint_is_range_and_mode_aware_and_keeps_export_enabled() {
    let directory = tempfile::tempdir().unwrap();
    for (mode, range, expected) in [
        (CaptionExport::Soft, (100, 400), true),
        (CaptionExport::Ass, (100, 400), true),
        (CaptionExport::Off, (100, 400), false),
        (CaptionExport::BurnIn, (100, 400), false),
        (CaptionExport::Soft, (500, 700), false),
    ] {
        let path = directory.path().join("out.mkv");
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1100.0, 900.0))
            .build_ui_state(
                move |ui, state: &mut Option<EditorApp>| {
                    let app = state.get_or_insert_with(|| {
                        let mut app = EditorApp::new_without_playback(
                            ui.ctx(),
                            crate::app::tests::settings(),
                            None,
                            None,
                        );
                        app.doc = Document::new(project(), None);
                        app.state.timeline.range =
                            Some((Time::from_millis(range.0), Time::from_millis(range.1)));
                        let mut dialog = crate::ui::export_dialog::ExportDialog::new(&app);
                        dialog.path = path.clone();
                        dialog.options.format = crate::export_presets::Format::MkvH264;
                        dialog.options.captions = mode;
                        dialog.options.hardware = false;
                        app.state.export_dialog = Some(dialog);
                        app
                    });
                    crate::ui::export_dialog::show(ui.ctx(), app);
                },
                None,
            );
        harness.run_steps(3);
        assert_eq!(
            harness.query_by_label(&ct_i18n::tr(KEY)).is_some(),
            expected
        );
        assert!(
            !harness
                .get_by_role_and_label(egui::accesskit::Role::Button, &ct_i18n::tr("export-start"))
                .accesskit_node()
                .is_disabled()
        );
        assert!(harness.state().as_ref().unwrap().state.export_run.is_none());
    }
}

#[test]
fn file_export_keeps_grouped_cues_at_root_time_also_from_an_open_group() {
    let ms = Time::from_millis;
    let directory = tempfile::tempdir().unwrap();
    let ctx = egui::Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    let source = "1\n00:00:00,200 --> 00:00:00,800\nOne\n\n2\n00:00:01,200 --> 00:00:01,800\nTwo\n\n3\n00:00:02,200 --> 00:00:02,800\nThree\n";
    let mut project = Project::default();
    let clips: Vec<_> = [0, 1000, 2000]
        .into_iter()
        .map(|start| {
            project
                .timeline
                .insert_clip(
                    0,
                    ct_model::Clip::new(
                        ms(start),
                        ms(1000),
                        ct_model::ClipSource::Color([20, 40, 60, 255]),
                        Time::ZERO,
                        None,
                    ),
                )
                .unwrap()
        })
        .collect();
    project.timeline.captions = CaptionTrack::parse(source, CaptionFormat::Srt).unwrap();
    // Only the grouped cue is animated, so the notice also needs nested cues.
    project.timeline.captions.cues[1].fade = Some(CaptionFade::preset(ms(600)));
    let group = project.timeline.group_clips(&[clips[1]]).unwrap();
    assert_eq!(
        project.timeline.captions.cues.len(),
        2,
        "grouping moved the middle cue into the group"
    );
    app.doc = Document::new(project.clone(), None);
    let expected = [
        (200, 800, "One"),
        (1200, 1800, "Two"),
        (2200, 2800, "Three"),
    ]
    .map(|(start, end, text)| (ms(start), ms(end), text.to_owned()));
    for open in [false, true] {
        if open {
            crate::ui::groups::open(&mut app, group);
            assert_eq!(app.project().timeline.captions.cues.len(), 1);
        }
        for (format, extension) in [(CaptionFormat::Srt, "srt"), (CaptionFormat::WebVtt, "vtt")] {
            app.state.notice = None;
            let path = directory.path().join(format!("grouped-{open}.{extension}"));
            export_file(&mut app, format, &path);
            let written = std::fs::read_to_string(&path).unwrap();
            let read = CaptionTrack::parse(&written, format).unwrap();
            assert_eq!(
                read.cues
                    .iter()
                    .map(|cue| (cue.start, cue.end, cue.text.clone()))
                    .collect::<Vec<_>>(),
                expected,
                "{format:?}, group open: {open}"
            );
            if format == CaptionFormat::Srt {
                assert_eq!(written, source, "unchanged import stays verbatim");
            }
            assert_eq!(app.state.notice.as_ref().unwrap().text, ct_i18n::tr(KEY));
        }
    }
    assert_eq!(app.root_project(), &project);
    assert!(!app.doc.editor.can_undo());
}
