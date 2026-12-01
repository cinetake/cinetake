//! Planning only; actual SCORM ZIP rendering belongs to the connected MCP case.
use super::*;
use crate::export_delivery::PreparedExport;
use ct_engine::{captions::CaptionExport, export::ExportKind};

fn exported(services: &Services) -> (Option<U64>, Option<ExportGrantProfile>) {
    let Outcome::Grants {
        export,
        export_profile,
        ..
    } = services.grants()
    else {
        panic!("grants")
    };
    (export, export_profile)
}

#[test]
fn scorm_preview_grant_replacement_root_plan_xml_guard_and_no_clobber_are_exact() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    let (ctx, mut app) = fixture();
    app.doc.editor.apply_untracked(|project| {
        project.settings.frame_rate = ct_model::FrameRate { num: 10, den: 1 }
    });
    app.state.timeline.range = Some((Time::from_millis(50), Time::from_millis(100)));
    app.state.playhead = Time(13);
    let before = app.root_project().clone();
    let history = (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    );
    let ui = (
        app.state.selection.clone(),
        app.state.playhead,
        app.state.timeline.range,
    );
    let mut services = Services::default();
    services
        .grant(directory.path().join("save.ctproj"), true)
        .unwrap();
    let save_id = services.save.as_ref().unwrap().id;
    services
        .grant(directory.path().join("old.mp4"), false)
        .unwrap();
    let mp4_id = services.export.as_ref().unwrap().id;
    services
        .grant_html(directory.path().join("old-html.zip"))
        .unwrap();
    let html_id = services.export.as_ref().unwrap().id;
    services
        .grant_scorm_preview(directory.path().join("preview.ZIP"))
        .unwrap();
    let preview_id = services.export.as_ref().unwrap().id;
    assert_ne!(preview_id, html_id);
    assert_eq!(services.save.as_ref().unwrap().id, save_id);
    assert_eq!(
        exported(&services),
        (
            Some(U64(preview_id)),
            Some(ExportGrantProfile::Scorm12Preview)
        )
    );
    for old in [mp4_id, html_id] {
        assert_eq!(
            services
                .execute(&mut app, &ctx, &Command::ExportStart { grant: U64(old) })
                .unwrap_err()
                .code,
            Code::NotFound
        );
    }
    let occupied = directory.path().join("occupied.zip");
    fs::write(&occupied, b"existing output stays").unwrap();
    for invalid in [
        directory.path().join("wrong.mp4"),
        PathBuf::from("relative.zip"),
        occupied.clone(),
    ] {
        assert!(services.grant_scorm_preview(invalid).is_err());
        assert_eq!(
            exported(&services),
            (
                Some(U64(preview_id)),
                Some(ExportGrantProfile::Scorm12Preview)
            )
        );
    }
    assert_eq!(fs::read(&occupied).unwrap(), b"existing output stays");

    let planned = directory.path().join("plan-only.zip");
    let prepared = super::super::scorm_preview::build(
        app.root_project(),
        planned.clone(),
        "Literal & <title>",
        ct_i18n::Language::English,
    )
    .unwrap();
    assert!(matches!(&prepared, PreparedExport::Html5(_)));
    let video = prepared.render_job();
    assert_eq!(video.range, (Time::ZERO, Time::from_millis(200)));
    assert_eq!(video.size, [32, 32]);
    assert_eq!(video.frame_rate, ct_model::FrameRate { num: 10, den: 1 });
    assert!(video.chapters && video.mux.fast_start);
    assert_eq!(video.captions, CaptionExport::Soft);
    let ExportKind::Video {
        encoder,
        audio: Some(audio),
        software_fallback,
        ..
    } = &video.kind
    else {
        panic!("software H264/AAC")
    };
    assert_eq!(encoder, "libx264");
    assert_eq!(audio.encoder, "aac");
    assert!(software_fallback.is_none());
    assert!(!planned.exists(), "planning publishes no ZIP or media");
    // This existing guard distinguishes Preview delivery without exposing its
    // private document plan or importing any supporting XML control resources.
    let bad_title = "XML control \u{1}";
    assert!(
        super::super::scorm_preview::build(
            app.root_project(),
            planned.clone(),
            bad_title,
            ct_i18n::Language::English,
        )
        .is_err()
    );
    assert!(
        super::super::html::build(
            app.root_project(),
            planned.clone(),
            bad_title,
            ct_i18n::Language::English,
        )
        .is_ok()
    );
    assert!(!planned.exists());

    services
        .grant_html(directory.path().join("replacement-html.zip"))
        .unwrap();
    assert!(matches!(
        exported(&services),
        (Some(_), Some(ExportGrantProfile::OfflineHtml))
    ));
    assert_eq!(
        services
            .execute(
                &mut app,
                &ctx,
                &Command::ExportStart {
                    grant: U64(preview_id)
                }
            )
            .unwrap_err()
            .code,
        Code::NotFound
    );
    services
        .grant(directory.path().join("replacement.mp4"), false)
        .unwrap();
    assert!(matches!(
        exported(&services),
        (Some(_), Some(ExportGrantProfile::SoftwareMp4))
    ));
    let late = directory.path().join("late.zip");
    services.grant_scorm_preview(late.clone()).unwrap();
    let late_id = services.export.as_ref().unwrap().id;
    fs::write(&late, b"later occupant stays").unwrap();
    assert_eq!(
        services
            .execute(
                &mut app,
                &ctx,
                &Command::ExportStart {
                    grant: U64(late_id)
                }
            )
            .unwrap_err()
            .code,
        Code::InvalidRequest
    );
    assert_eq!(fs::read(&late).unwrap(), b"later occupant stays");
    assert_eq!(
        exported(&services),
        (Some(U64(late_id)), Some(ExportGrantProfile::Scorm12Preview))
    );
    assert!(services.job.is_none());
    assert_eq!(services.save.as_ref().unwrap().id, save_id);
    assert_eq!(app.root_project(), &before);
    assert_eq!(
        (
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.editor.redo_id(),
            app.doc.is_dirty()
        ),
        history
    );
    assert_eq!(
        (
            app.state.selection.clone(),
            app.state.playhead,
            app.state.timeline.range
        ),
        ui
    );
}
