use super::super::{Destination, Job, Services};
use super::*;
use crate::{EditorApp, automation::protocol::*, document::Document, settings::Settings};
use ct_engine::{captions::CaptionExport, export::ExportKind};
use ct_model::{Clip, ClipSource, FrameRate, Timeline};
use std::{
    fs,
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

fn project() -> Project {
    let mut project = Project::default();
    project.settings.canvas = [32, 32];
    project.settings.frame_rate = FrameRate::new(10, 1);
    project.timeline = Timeline::with_tracks(1);
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Color([255, 0, 0, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project
}

#[test]
fn animated_gif_fixed_plan_profile_literal_clocks_buffer_budget_and_destination_refusals() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let parent = fs::canonicalize(dir.path()).unwrap();
    let path = parent.join("planned.gif");
    let mut p = project();
    let prepared = build(&p, path.clone()).unwrap();
    let job = prepared.render_job();
    assert_eq!(job.path, path);
    assert_eq!(job.range, (Time::ZERO, Time::from_millis(1000)));
    assert_eq!(job.size, [32, 32]);
    assert_eq!(job.frame_rate, FrameRate::new(10, 1));
    assert!(matches!(job.kind, ExportKind::Gif));
    assert_eq!(job.captions, CaptionExport::BurnIn);
    assert!(!job.chapters);
    assert_eq!(checked_buffer_input(job).unwrap(), 10);
    assert!(!path.exists());
    // Independently calculated literal counts, including a frame boundary rounded
    // from (3/11)seconds to tick192436364 by the existing rational clock.
    for (rate, ticks, frames) in [
        (FrameRate::new(10, 1), 705600000, 10),
        (FrameRate::new(10, 1), 70560000, 1),
        (FrameRate::new(10, 1), 70560001, 2),
        (FrameRate::new(11, 3), 192436364, 1),
        (FrameRate::new(11, 3), 192436365, 2),
    ] {
        p.settings.frame_rate = rate;
        p.timeline.tracks[0].clips[0].duration = Time(ticks);
        let prepared = build(&p, path.clone()).unwrap();
        assert_eq!(checked_buffer_input(prepared.render_job()).unwrap(), frames);
        assert_eq!(
            ct_engine::export::frame_count(prepared.render_job()),
            frames
        );
    }
    p.settings.frame_rate = FrameRate::FPS_29_97;
    p.timeline.tracks[0].clips[0].duration = Time::from_millis(1000);
    let prepared = build(&p, path.clone()).unwrap();
    assert_eq!(prepared.render_job().frame_rate, FrameRate::FPS_25);
    assert_eq!(checked_buffer_input(prepared.render_job()).unwrap(), 25);
    p.settings.frame_rate = FrameRate::new(1, 1);
    p.timeline.tracks[0].clips[0].duration = Time::from_seconds(65536.0);
    let prepared = build(&p, path.clone()).unwrap();
    assert_eq!(checked_buffer_input(prepared.render_job()).unwrap(), 65536);
    assert_eq!(65536_u128 * 32 * 32 * 4, MAX_BUFFER_INPUT_BYTES);
    p.timeline.tracks[0].clips[0].duration += Time(1);
    assert_eq!(
        build(&p, path.clone()).err().unwrap().code,
        Code::ResourceLimit
    );
    p.timeline.tracks[0].clips[0].duration = Time::MAX;
    assert_eq!(
        build(&p, path.clone()).err().unwrap().code,
        Code::ResourceLimit
    );
    for reason in 0..5 {
        let mut p = project();
        match reason {
            0 => p.timeline.tracks[0].clips[0].duration = Time::ZERO,
            1 => {
                p.timeline.tracks[0].clips[0].start = Time::MAX;
                p.timeline.tracks[0].clips[0].duration = Time(1);
            }
            2 => p.settings.canvas = [3, 32],
            3 => p.settings.frame_rate = FrameRate { num: 0, den: 1 },
            _ => {
                p.settings.frame_rate = FrameRate {
                    num: u32::MAX,
                    den: 1,
                }
            }
        };
        assert_eq!(
            build(&p, path.clone()).err().unwrap().code,
            Code::InvalidEdit
        );
    }
    let profile = ExportGrantProfile::AnimatedGif;
    assert_eq!(
        serde_json::to_value(profile).unwrap(),
        serde_json::json!("animated_gif")
    );
    assert_eq!(
        serde_json::from_value::<ExportGrantProfile>(serde_json::json!("animated_gif")).unwrap(),
        profile
    );
    for invalid in [
        serde_json::json!("AnimatedGif"),
        serde_json::json!("gif"),
        serde_json::json!(["animated_gif"]),
        serde_json::json!(null),
    ] {
        assert!(serde_json::from_value::<ExportGrantProfile>(invalid).is_err());
    }
    let ctx = egui::Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    app.doc = Document::new(project(), None);
    let mut services = Services::default();
    let output = parent.join("approved.gif");
    services.grant_animated_gif(output.clone()).unwrap();
    let grant = services.export.as_ref().unwrap().id;
    assert_eq!(services.export.as_ref().unwrap().path, output);
    assert!(
        matches!(services.grants(),Outcome::Grants{export:Some(U64(id)),export_profile:Some(ExportGrantProfile::AnimatedGif),..}if id==grant)
    );
    assert!(
        services
            .grant_animated_gif(parent.join("wrong.mp4"))
            .is_err()
    );
    let occupied = parent.join("occupied.gif");
    fs::write(&occupied, b"old GIF remains").unwrap();
    assert!(services.grant_animated_gif(occupied.clone()).is_err());
    assert_eq!(services.export.as_ref().unwrap().id, grant);
    assert_eq!(fs::read(occupied).unwrap(), b"old GIF remains");
    let before = app.root_project().clone();
    fs::write(&output, b"late GIF destination remains").unwrap();
    assert!(
        services
            .execute(&mut app, &ctx, &Command::ExportStart { grant: U64(grant) })
            .is_err()
    );
    assert_eq!(fs::read(&output).unwrap(), b"late GIF destination remains");
    assert!(services.job.is_none());
    assert_eq!(services.export.as_ref().unwrap().id, grant);
    assert_eq!(app.root_project(), &before);
    let invalid = parent.join("invalid-plan.gif");
    services.grant_animated_gif(invalid.clone()).unwrap();
    let grant = services.export.as_ref().unwrap().id;
    app.doc
        .editor
        .apply_root_untracked(|p| p.settings.canvas = [0, 32]);
    let before = app.root_project().clone();
    assert_eq!(
        services
            .execute(&mut app, &ctx, &Command::ExportStart { grant: U64(grant) })
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    assert!(services.job.is_none());
    assert_eq!(services.export.as_ref().unwrap().id, grant);
    assert!(!invalid.exists());
    assert_eq!(app.root_project(), &before);
    app.doc.editor.apply_root_untracked(|p| {
        p.settings.canvas = [32, 32];
        p.settings.frame_rate = FrameRate::new(1, 1);
        p.timeline.tracks[0].clips[0].duration = Time::from_seconds(65536.0) + Time(1);
    });
    let before = app.root_project().clone();
    assert_eq!(
        services
            .execute(&mut app, &ctx, &Command::ExportStart { grant: U64(grant) })
            .unwrap_err()
            .code,
        Code::ResourceLimit
    );
    assert!(services.job.is_none());
    assert_eq!(services.export.as_ref().unwrap().id, grant);
    assert!(!invalid.exists());
    assert_eq!(app.root_project(), &before);
}

#[test]
fn animated_gif_cancel_keeps_destination_custody_until_actual_held_worker_retirement() {
    let dir = tempfile::tempdir().unwrap();
    let parent = fs::canonicalize(dir.path()).unwrap();
    let path = parent.join("held.gif");
    let ctx = egui::Context::default();
    let mut services = Services::default();
    services.grant_animated_gif(path.clone()).unwrap();
    let destination = services.export.take().unwrap();
    assert_eq!(destination.path, path);
    assert_eq!(destination.export_profile, ExportGrantProfile::AnimatedGif);
    let (started_tx, started_rx) = crossbeam_channel::bounded(1);
    let (release_tx, release_rx) = crossbeam_channel::bounded(1);
    let run = crate::ui::export_dialog::ExportRun::launch(&ctx, path.clone(), move |cancel, _| {
        started_tx.send(()).unwrap();
        release_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(cancel.load(Ordering::Relaxed));
        Err("cancelled held fixture".into())
    })
    .unwrap();
    services.job = Some(Job {
        id: 2,
        run,
        _destination: destination,
        cancelled: false,
    });
    started_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    services.revoke();
    services.poll();
    assert!(services.busy());
    assert!(matches!(services.status(2).unwrap(),Outcome::Job{state,..}if state=="cancelling"));
    assert_eq!(services.job.as_ref().unwrap()._destination.path, path);
    assert_eq!(
        services.job.as_ref().unwrap()._destination.export_profile,
        ExportGrantProfile::AnimatedGif
    );
    assert!(!path.exists());
    release_tx.send(()).unwrap();
    let until = Instant::now() + Duration::from_secs(3);
    while services.busy() && Instant::now() < until {
        services.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!services.busy());
    assert!(matches!(services.status(2).unwrap(),Outcome::Job{state,..}if state=="cancelled"));
    assert!(!path.exists());
    assert_eq!(fs::read_dir(parent).unwrap().count(), 0);
    // Exact extension and pinning is still owned by the shared Destination type.
    assert!(Destination::new(3, std::path::PathBuf::from("relative.gif"), "gif").is_err());
}
