//! Grants/plans and held owned retirement; real ZIP export belongs to the MCP case.
use super::super::html as profile;
use super::*;
use crate::automation::session::Session;
use crate::export_presets::{AudioCodec, Format, VideoCodec};
use ct_engine::{captions::CaptionExport, export::ExportKind};
use std::sync::atomic::Ordering;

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
fn html_grants_fixed_plan_replacement_refusals_and_revoked_owner_keep_retirement_custody() {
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
    assert_eq!(exported(&services), (None, None));
    services
        .grant(directory.path().join("retained.ctproj"), true)
        .unwrap();
    let save_id = services.save.as_ref().unwrap().id;
    services
        .grant(directory.path().join("old.mp4"), false)
        .unwrap();
    let mp4_id = services.export.as_ref().unwrap().id;
    assert_eq!(
        exported(&services),
        (Some(U64(mp4_id)), Some(ExportGrantProfile::SoftwareMp4))
    );
    let html_path = directory.path().join("new.ZIP");
    services.grant_html(html_path.clone()).unwrap();
    let html_id = services.export.as_ref().unwrap().id;
    assert_ne!(html_id, mp4_id);
    assert_eq!(services.save.as_ref().unwrap().id, save_id);
    assert_eq!(
        exported(&services),
        (Some(U64(html_id)), Some(ExportGrantProfile::OfflineHtml))
    );
    for invalid in [
        directory.path().join("wrong.mp4"),
        PathBuf::from("relative.zip"),
    ] {
        assert!(services.grant_html(invalid).is_err());
        assert_eq!(
            exported(&services),
            (Some(U64(html_id)), Some(ExportGrantProfile::OfflineHtml))
        );
    }
    let occupied = directory.path().join("occupied.zip");
    fs::write(&occupied, b"retained existing output").unwrap();
    assert!(services.grant_html(occupied.clone()).is_err());
    assert_eq!(fs::read(&occupied).unwrap(), b"retained existing output");
    assert_eq!(
        exported(&services),
        (Some(U64(html_id)), Some(ExportGrantProfile::OfflineHtml))
    );
    assert_eq!(
        services
            .execute(&mut app, &ctx, &Command::ExportStart { grant: U64(mp4_id) })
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
    assert_eq!(
        services
            .execute(
                &mut app,
                &ctx,
                &Command::ExportStart {
                    grant: U64(html_id)
                }
            )
            .unwrap_err()
            .code,
        Code::NotFound
    );

    let options = profile::options(app.root_project());
    assert_eq!(
        options,
        ExportOptions {
            hardware: false,
            format: Format::Mp4H264,
            captions: CaptionExport::Soft,
            exact_size: Some([32, 32]),
            frame_rate: Some(ct_model::FrameRate { num: 10, den: 1 }),
            range: None,
            chapters: true,
            ..Default::default()
        }
    );
    let encoding = options.encoding();
    assert_eq!(encoding.video, Some(VideoCodec::H264));
    assert_eq!(encoding.audio, Some(AudioCodec::Aac));
    let plan_path = directory.path().join("plan-only.zip");
    let prepared = profile::build(
        app.root_project(),
        plan_path.clone(),
        "Literal title",
        ct_i18n::Language::English,
    )
    .unwrap();
    assert!(matches!(
        &prepared,
        export_delivery::PreparedExport::Html5(_)
    ));
    let video = prepared.render_job();
    assert_eq!(
        video.range,
        (Time::ZERO, Time::from_millis(200)),
        "HTML grant ignores the UI range"
    );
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
    assert!(
        !plan_path.exists(),
        "building the shared plan publishes nothing"
    );

    let late = directory.path().join("late.zip");
    services.grant_html(late.clone()).unwrap();
    let late_id = services.export.as_ref().unwrap().id;
    fs::write(&late, b"another owner won").unwrap();
    assert!(
        services
            .execute(
                &mut app,
                &ctx,
                &Command::ExportStart {
                    grant: U64(late_id)
                }
            )
            .is_err()
    );
    assert_eq!(fs::read(&late).unwrap(), b"another owner won");
    assert_eq!(services.export.as_ref().unwrap().id, late_id);
    assert!(services.job.is_none());
    let alias = directory.path().join("document-alias.zip");
    services.grant_html(alias.clone()).unwrap();
    let alias_id = services.export.as_ref().unwrap().id;
    app.doc.path = Some(alias.clone());
    assert!(
        services
            .execute(
                &mut app,
                &ctx,
                &Command::ExportStart {
                    grant: U64(alias_id)
                }
            )
            .is_err()
    );
    assert!(!alias.exists());
    assert!(services.job.is_none());
    app.doc.path = None;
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

    app.doc.editor.apply_untracked(|project| {
        project
            .training
            .questions
            .push(ct_model::training::Question {
                id: 1,
                time: Time::from_millis(1000),
                prompt: "Outside current content".into(),
                choices: vec!["A".into(), "B".into()],
                correct: 0,
                correct_feedback: String::new(),
                incorrect_feedback: String::new(),
                kind: ct_model::training::QuestionKind::SingleChoice,
                correct_choices: Vec::new(),
                weight: 1,
            })
    });
    let invalid_before = app.root_project().clone();
    let invalid_path = directory.path().join("training-refused.zip");
    services.grant_html(invalid_path.clone()).unwrap();
    let invalid_id = services.export.as_ref().unwrap().id;
    assert!(
        services
            .execute(
                &mut app,
                &ctx,
                &Command::ExportStart {
                    grant: U64(invalid_id)
                }
            )
            .is_err()
    );
    assert_eq!(app.root_project(), &invalid_before);
    assert!(!invalid_path.exists());
    assert!(services.job.is_none());
    assert_eq!(services.export.as_ref().unwrap().id, invalid_id);
    app.doc
        .editor
        .apply_untracked(|project| project.training.questions.clear());

    let owned_before = app.root_project().clone();
    let owned_history = (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    );
    let mut session = Session::new(&app, "html-retirement-owner-test".into()).unwrap();
    let held_path = directory.path().join("held.zip");
    session.files.grant_html(held_path.clone()).unwrap();
    let destination = session.files.export.take().unwrap();
    let consumed_grant = destination.id;
    let job_id = session.files.id().unwrap();
    let (started_tx, started_rx) = crossbeam_channel::bounded(1);
    let (release_tx, release_rx) = crossbeam_channel::bounded(1);
    let run = ExportRun::launch(&ctx, destination.path.clone(), move |cancel, _| {
        started_tx.send(()).unwrap();
        release_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(cancel.load(Ordering::Relaxed));
        Err("cancelled".into())
    })
    .unwrap();
    session.files.job = Some(Job {
        id: job_id,
        run,
        _destination: destination,
        cancelled: false,
    });
    started_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    let replacement = app.doc.editor.clone();
    let old = std::mem::replace(&mut app.doc.editor, replacement);
    assert!(!session.observe(&app));
    app.doc.editor = old;
    session.files.poll();
    assert!(
        session.files.busy(),
        "cancelled owner still retains the actual worker"
    );
    assert!(
        matches!(session.files.status(job_id).unwrap(), Outcome::Job { state, .. } if state == "cancelling")
    );
    assert_eq!(
        session
            .files
            .job
            .as_ref()
            .unwrap()
            ._destination
            .export_profile,
        ExportGrantProfile::OfflineHtml
    );
    assert_eq!(exported(&session.files), (None, None));
    let request = Request {
        version: API_VERSION,
        sequence: U64(1),
        document: Some(session.document_ref(&app)),
        command: Command::ExportStart {
            grant: U64(consumed_grant),
        },
    };
    assert_eq!(
        session
            .dispatch(&mut app, &ctx, request)
            .result
            .unwrap_err()
            .code,
        Code::Revoked
    );
    assert!(!held_path.exists());
    release_tx.send(()).unwrap();
    let until = Instant::now() + Duration::from_secs(3);
    while session.files.busy() && Instant::now() < until {
        session.files.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!session.files.busy());
    assert!(
        matches!(session.files.status(job_id).unwrap(), Outcome::Job { state, .. } if state == "cancelled")
    );
    assert!(!held_path.exists());
    assert_eq!(app.root_project(), &owned_before);
    assert_eq!(
        (
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.editor.redo_id(),
            app.doc.is_dirty()
        ),
        owned_history
    );
}
