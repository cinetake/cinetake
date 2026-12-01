use super::*;

fn generated(session: &Session) {
    use ct_media::{InputFormat, MediaWriter, RateControl, VideoSettings, VideoStream};
    let video = VideoStream {
        settings: VideoSettings {
            encoder: "ffv1".into(),
            width: 32,
            height: 24,
            frame_rate: ct_model::FrameRate::new(10, 1),
            rate: RateControl::Quality(0),
            keyframe_interval: Some(1),
            preset: None,
        },
        input: InputFormat::Rgba,
        title: Some(ct_model::media::stream_title::SCREEN.into()),
    };
    let mut writer = MediaWriter::create_recording(&session.paths().media, &[video], &[]).unwrap();
    for _ in 0..4 {
        writer
            .write_video_to(0, &[20, 100, 180, 255].repeat(32 * 24), 32, 24)
            .unwrap();
    }
    writer.finish().unwrap();
    let mut cursor = ct_model::cursor::CursorWriter::new(
        std::fs::File::create(&session.paths().cursor).unwrap(),
        32,
        24,
    )
    .unwrap();
    cursor.flush().unwrap();
}

#[test]
fn asynchronous_ready_recording_is_adopted_once_in_one_undo() {
    let directory = tempfile::tempdir().unwrap();
    let registry = ct_capture::recovery::Registry::new(directory.path().join("registry"));
    let lease = registry
        .begin(&directory.path().join("generated.mkv"))
        .unwrap();
    generated(&lease);
    let files = RecordedFiles {
        video: lease.paths().media.clone(),
        cursor: lease.paths().cursor.clone(),
        webcam: None,
    };
    let worker_lease = lease.clone();
    let pending = Pending::with_work(
        Operation::Stop,
        files,
        Some(lease),
        Box::new(move || {
            let published = worker_lease.finish().unwrap();
            Completion::Stopped(Ok(Box::new(Recording {
                path: published.path.clone(),
                cursor_path: published.cursor_path.clone().unwrap(),
                duration: ct_model::Time::from_millis(400),
                frames: 4,
                webcam: None,
                webcam_error: None,
                session: Some(published),
                dropped_audio_frames: 0,
            })))
        }),
    );
    let mut h = harness(Fixture {
        app: None,
        session: Some(session(pending)),
        entered: Arc::new(AtomicBool::new(false)),
        presented: None,
        started: false,
        directory: directory.path().to_owned(),
    });
    h.run_steps(3);
    let before = h.state().app.as_ref().unwrap().root_project().clone();
    h.get_by_role_and_label(
        egui::accesskit::Role::Button,
        &format!("{}  {}", egui_phosphor::regular::STOP, tr("recorder-stop")),
    )
    .click();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        h.run_steps(1);
        if h.state()
            .app
            .as_ref()
            .unwrap()
            .root_project()
            .timeline
            .all_clip_ids()
            .len()
            == 1
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "generated recording was not adopted"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    h.run_steps(8);
    let app = h.state_mut().app.as_mut().unwrap();
    assert_eq!(app.root_project().media.len(), 1);
    assert_eq!(app.root_project().timeline.all_clip_ids().len(), 1);
    app.doc.editor.undo();
    assert_eq!(
        app.root_project(),
        &before,
        "all media and clips belong to one placement undo"
    );
    h.run_steps(5);
    assert_eq!(
        h.state().app.as_ref().unwrap().root_project(),
        &before,
        "a consumed Ready result cannot reimport after Undo"
    );
    drop(h);
    assert!(
        registry.discover().unwrap().is_empty(),
        "durable adoption acknowledges the one managed session"
    );
    directory.close().unwrap();
}
