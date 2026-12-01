//! Fixed RIFF bounds/plans and the unchanged owned-worker destination lifetime.
use super::super::{ExportGrantProfile, ExportRun, Job, Services};
use super::*;
use crate::{
    EditorApp,
    automation::{protocol::*, session::Session},
    document::Document,
};
use ct_engine::export::ExportKind;
use ct_model::{Clip, ClipSource, Timeline};
use egui::Context;
use std::time::{Duration, Instant};

fn fixture() -> (Context, EditorApp) {
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(1);
    project.settings.canvas = [63, 47];
    project.settings.frame_rate = FrameRate {
        num: 30_000,
        den: 1001,
    };
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(200),
                ClipSource::Color([20, 40, 60, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    app.doc = Document::new(project, None);
    (ctx, app)
}
fn settle(files: &mut Services) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while files.busy() {
        files.poll();
        assert!(
            Instant::now() < deadline,
            "held owned WAV worker must retire"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn wav_fixed_plan_preserves_floor_clock_and_checks_ceil_riff_bounds_before_consumption() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let (ctx, mut app) = fixture();
    assert_eq!(checked_frames(Time::from_samples(1, 48_000)).unwrap(), 1);
    for end in [
        Time::ZERO,
        Time(-1),
        Time(1),
        Time::from_samples(1, 48_000) - Time(1),
    ] {
        assert_eq!(checked_frames(end).unwrap_err().code, Code::InvalidEdit);
    }
    let max_frames = (u128::from(u32::MAX) - 1 - RIFF_RESERVE) / BYTES_PER_FRAME;
    let max_end = Time::from_samples(max_frames as i64, 48_000);
    assert_eq!(checked_frames(max_end).unwrap(), max_frames as u64);
    assert_eq!(
        checked_frames(max_end + Time(1)).unwrap_err().code,
        Code::ResourceLimit
    );
    assert_eq!(
        checked_frames(Time::MAX).unwrap_err().code,
        Code::ResourceLimit
    );
    assert_eq!(
        checked_frames(Time::from_seconds(3.0 * 3600.0)).unwrap(),
        3 * 3600 * 48_000,
        "no unrelated short analysis/export cap"
    );
    let end = Time::from_samples(1001, 48_000) + Time(7);
    app.doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[0].clips[0].duration = end);
    let before = app.root_project().clone();
    let prepared = build(app.root_project(), dir.path().join("plan.wav")).unwrap();
    let job = prepared.render_job();
    assert_eq!(job.range, (Time::ZERO, end));
    assert_eq!(job.range.1.to_samples(48_000), 1001);
    assert_eq!(checked_frames(end).unwrap(), 1001);
    assert_eq!(job.size, [2, 2]);
    assert_eq!(job.frame_rate, FrameRate::FPS_30);
    assert!(!job.chapters);
    assert_eq!(job.captions, CaptionExport::Off);
    assert_eq!(job.mux.container, ct_media::Container::Wav);
    assert!(!job.mux.fast_start);
    let ExportKind::Audio(audio) = &job.kind else {
        panic!("audio-only plan")
    };
    assert_eq!(
        (
            audio.encoder.as_str(),
            audio.sample_rate,
            audio.channels,
            audio.bitrate
        ),
        ("pcm_s16le", 48_000, 2, None)
    );
    assert_eq!(app.root_project(), &before);
    assert!(!dir.path().join("plan.wav").exists());
    assert_eq!(
        serde_json::to_value(ExportGrantProfile::AudioWav).unwrap(),
        serde_json::json!("audio_wav")
    );
    assert_eq!(
        serde_json::from_value::<ExportGrantProfile>(serde_json::json!("audio_wav")).unwrap(),
        ExportGrantProfile::AudioWav
    );
    for value in [
        serde_json::json!("wav"),
        serde_json::json!("AudioWav"),
        serde_json::json!({"audio_wav":null}),
        serde_json::json!(["audio_wav"]),
    ] {
        assert!(serde_json::from_value::<ExportGrantProfile>(value).is_err());
    }
    let mut files = Services::default();
    files.grant(dir.path().join("previous.mp4"), false).unwrap();
    let old = files.export.as_ref().unwrap().id;
    for bad in [PathBuf::from("relative.wav"), dir.path().join("wrong.mp4")] {
        assert!(files.grant_audio_wav(bad).is_err());
        assert_eq!(files.export.as_ref().unwrap().id, old);
    }
    let output = dir.path().join("approved.WAV");
    files.grant_audio_wav(output.clone()).unwrap();
    let grant = files.export.as_ref().unwrap().id;
    assert_eq!(
        files.export.as_ref().unwrap().export_profile,
        ExportGrantProfile::AudioWav
    );
    app.doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[0].clips[0].duration = max_end + Time(1));
    assert_eq!(
        files
            .execute(&mut app, &ctx, &Command::ExportStart { grant: U64(grant) })
            .unwrap_err()
            .code,
        Code::ResourceLimit
    );
    assert!(files.job.is_none());
    assert_eq!(files.export.as_ref().unwrap().id, grant);
    assert!(!output.exists());
    app.doc.editor.apply_root_untracked(|p| {
        p.timeline.tracks[0].clips[0].start = Time::MAX;
        p.timeline.tracks[0].clips[0].duration = Time(1);
    });
    assert_eq!(
        admit(app.root_project()).unwrap_err().code,
        Code::InvalidEdit
    );
    assert_eq!(files.export.as_ref().unwrap().id, grant);
    app.doc.editor.apply_root_untracked(|p| {
        p.timeline.tracks[0].clips[0].start = Time::ZERO;
        p.timeline.tracks[0].clips[0].duration = end;
    });
    std::fs::write(&output, b"late existing WAV sentinel").unwrap();
    assert_eq!(
        files
            .execute(&mut app, &ctx, &Command::ExportStart { grant: U64(grant) })
            .unwrap_err()
            .code,
        Code::InvalidRequest
    );
    assert_eq!(
        std::fs::read(&output).unwrap(),
        b"late existing WAV sentinel"
    );
    assert!(files.job.is_none());
    assert_eq!(files.export.as_ref().unwrap().id, grant);
}

#[test]
fn wav_cancel_and_reused_owner_retain_real_worker_and_destination_until_joined() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let (ctx, mut app) = fixture();
    let before = app.root_project().clone();
    let mut session = Session::new(&app, "wav-owned-retirement-valid-token".into()).unwrap();
    // Destination approval retains the canonical Windows parent. Supply that
    // same exact path so the unchanged held-path assertion tests its custody.
    let path = dir.path().canonicalize().unwrap().join("held-owned.wav");
    session.files.grant_audio_wav(path.clone()).unwrap();
    let destination = session.files.export.take().unwrap();
    let job = session.files.id().unwrap();
    let (started_tx, started_rx) = crossbeam_channel::bounded(1);
    let (release_tx, release_rx) = crossbeam_channel::bounded(1);
    let run = ExportRun::launch(&ctx, destination.path.clone(), move |cancel, _| {
        started_tx.send(()).unwrap();
        release_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(cancel.load(std::sync::atomic::Ordering::Relaxed));
        Err("cancelled held WAV worker".into())
    })
    .unwrap();
    session.files.job = Some(Job {
        id: job,
        run,
        _destination: destination,
        cancelled: false,
    });
    started_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    let status = session
        .files
        .execute(&mut app, &ctx, &Command::JobCancel { job: U64(job) })
        .unwrap()
        .unwrap();
    let replacement = app.doc.editor.clone();
    let old = std::mem::replace(&mut app.doc.editor, replacement);
    assert!(!session.observe(&app));
    app.doc.editor = old;
    session.files.poll();
    let held = session.files.busy();
    let held_profile = session
        .files
        .job
        .as_ref()
        .unwrap()
        ._destination
        .export_profile;
    let held_path = session
        .files
        .job
        .as_ref()
        .unwrap()
        ._destination
        .path
        .clone();
    // Always release before assertions/Drop, which explicitly joins G8 work.
    release_tx.send(()).unwrap();
    settle(&mut session.files);
    assert!(
        matches!(status,Outcome::Job { state,completed_frames:None,total_frames:None,.. } if state=="cancelling")
    );
    assert!(held);
    assert_eq!(held_profile, ExportGrantProfile::AudioWav);
    assert_eq!(held_path, path);
    assert!(session.files.export.is_none());
    assert!(
        matches!(session.files.status(job).unwrap(),Outcome::Job { state,.. } if state=="cancelled")
    );
    assert!(!path.exists());
    assert_eq!(app.root_project(), &before);
    assert!(!app.doc.editor.can_undo());
}
