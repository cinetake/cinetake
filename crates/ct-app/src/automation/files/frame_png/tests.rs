use super::super::{Destination, Job, Services};
use super::*;
use crate::{automation::protocol::*, document::Document, settings::Settings};
use ct_model::{Clip, ClipSource, Group, Timeline};
use std::{fs, sync::atomic::Ordering, time::Duration};

fn fixture() -> (Context, EditorApp) {
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut project = Project::default();
    project.settings.canvas = [32, 24];
    let id = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(200),
                ClipSource::Color([40, 80, 120, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    app.doc = Document::new(project, None);
    app.state.selection = vec![id];
    app.state.playhead = Time::from_millis(50);
    app.state.timeline.range = Some((Time(1), Time::from_millis(100)));
    (ctx, app)
}

fn settle(services: &mut Services) {
    let until = Instant::now() + Duration::from_secs(30);
    while services.busy() && Instant::now() < until {
        services.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!services.busy(), "owned PNG worker did not retire");
}

#[test]
fn frame_png_shared_writer_publishes_literal_pixels_without_editor_changes() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    let (ctx, mut app) = fixture();
    let before = app.root_project().clone();
    let selection = app.state.selection.clone();
    let playhead = app.state.playhead;
    let player_time = app.player.position();
    let range = app.state.timeline.range;
    let revision = app.doc.editor.revision();
    let mut services = Services::default();
    let path = directory.path().join("generated.png");
    services.grant_frame_png(path.clone()).unwrap();
    let grant = services.export.as_ref().unwrap().id;
    let started = services
        .execute(&mut app, &ctx, &Command::ExportStart { grant: U64(grant) })
        .unwrap()
        .unwrap();
    let Outcome::Job {
        job,
        total_frames: Some(U64(1)),
        ..
    } = started
    else {
        panic!("PNG must announce its single frame immediately")
    };
    assert!(services.export.is_none());
    settle(&mut services);
    assert!(matches!(services.status(job.0).unwrap(), Outcome::Job {
        state, error: None, completed_frames: Some(U64(1)), total_frames: Some(U64(1)), ..
    } if state == "completed"));
    let image = image::open(&path).unwrap().into_rgba8();
    assert_eq!(image.dimensions(), (32, 24));
    assert_eq!(image.get_pixel(16, 12).0, [40, 80, 120, 255]);
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.revision(), revision);
    assert_eq!(app.state.selection, selection);
    assert_eq!(app.state.playhead, playhead);
    assert_eq!(app.player.position(), player_time);
    assert_eq!(app.state.timeline.range, range);
    assert!(app.doc.path.is_none());
    assert!(!app.doc.editor.can_undo());
    assert!(!app.doc.editor.can_redo());
    let bytes = fs::read(&path).unwrap();
    assert!(services.grant_frame_png(path.clone()).is_err());
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn frame_png_admission_and_collision_keep_the_unconsumed_grant() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    let (ctx, mut app) = fixture();
    let mut services = Services::default();
    let path = directory.path().join("guarded.png");
    services.grant_frame_png(path.clone()).unwrap();
    let grant = services.export.as_ref().unwrap().id;
    assert!(
        services
            .grant_frame_png(directory.path().join("wrong.mp4"))
            .is_err()
    );
    assert_eq!(services.export.as_ref().unwrap().id, grant);
    let command = Command::ExportStart { grant: U64(grant) };
    app.state.playhead = Time(-1);
    app.state.preview_time = Some(Time::ZERO);
    assert_eq!(
        services.execute(&mut app, &ctx, &command).unwrap_err().code,
        Code::Busy
    );
    app.state.preview_time = None;
    assert_eq!(
        services.execute(&mut app, &ctx, &command).unwrap_err().code,
        Code::InvalidEdit
    );
    app.state.playhead = Time::from_millis(201);
    assert_eq!(admit(&app).unwrap_err().code, Code::InvalidEdit);
    app.state.playhead = Time::from_millis(200);
    assert_eq!(admit(&app).unwrap(), Time::from_millis(200));
    fs::write(&path, b"late output").unwrap();
    assert!(services.execute(&mut app, &ctx, &command).is_err());
    assert_eq!(services.export.as_ref().unwrap().id, grant);
    assert_eq!(fs::read(&path).unwrap(), b"late output");
    assert!(services.job.is_none());
    let mut root = Project::default();
    let mut child = Timeline::with_tracks(1);
    child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(200),
                ClipSource::Color([40, 80, 120, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let group = root
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(200),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(200)),
            ),
        )
        .unwrap();
    app.doc = Document::new(root, None);
    assert!(app.doc.editor.focus(vec![group]));
    assert_eq!(admit(&app).unwrap_err().code, Code::InvalidEdit);
    assert!(app.doc.editor.focus(vec![]));
    app.doc.editor.apply_untracked(|project| {
        project.timeline.tracks[0].clips[0].start = Time(i64::MAX);
        project.timeline.tracks[0].clips[0].duration = Time(1);
    });
    assert_eq!(admit(&app).unwrap_err().code, Code::InvalidEdit);
    assert_eq!(services.export.as_ref().unwrap().id, grant);
    assert!(!app.doc.editor.can_undo());
}

#[test]
fn frame_png_cancel_retains_destination_until_actual_worker_retirement() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    let (ctx, app) = fixture();
    let mut destination =
        Destination::new(1, directory.path().join("cancelled.png"), "png").unwrap();
    destination.export_profile = ExportGrantProfile::FramePng;
    let path = destination.path.clone();
    let (started_tx, started_rx) = crossbeam_channel::bounded(1);
    let (release_tx, release_rx) = crossbeam_channel::bounded(1);
    let run = ExportRun::launch(&ctx, path.clone(), move |cancel, _| {
        started_tx.send(()).unwrap();
        release_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(cancel.load(Ordering::Relaxed));
        Err("cancelled".into())
    })
    .unwrap();
    let mut services = Services {
        job: Some(Job {
            id: 2,
            run,
            _destination: destination,
            cancelled: false,
        }),
        ..Default::default()
    };
    started_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    services.revoke();
    services.poll();
    let held_busy = services.busy();
    let held_status = services.status(2).unwrap();
    let held_path = services.job.as_ref().unwrap()._destination.path.clone();
    // Release held work before assertions/Drop: automation joins its owned worker.
    release_tx.send(()).unwrap();
    settle(&mut services);
    assert!(held_busy);
    assert_eq!(held_path, path);
    assert!(
        matches!(held_status, Outcome::Job { state, completed_frames: Some(U64(0)),
        total_frames: Some(U64(1)), .. } if state == "cancelling")
    );
    assert!(
        matches!(services.status(2).unwrap(), Outcome::Job { state, .. } if state == "cancelled")
    );
    assert!(!path.exists());
    assert!(!app.doc.editor.can_undo());
}
