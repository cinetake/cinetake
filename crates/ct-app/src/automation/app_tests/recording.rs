//! Authenticated pipe, approved region, real bar/finalizer and managed adoption.
//! All frames and input logs are generated in an owned temporary directory.
use super::*;
use ct_capture::region::{Monitor, Selection};
use ct_capture::{CaptureSource, Recorder, RecorderError, RecordingSettings, recovery::Registry};
use ct_media::{InputFormat, MediaWriter, RateControl, VideoSettings, VideoStream};

fn document(h: &Fixture) -> DocumentRef {
    h.app
        .automation
        .session
        .as_ref()
        .unwrap()
        .document_ref(&h.app)
}

fn monitor() -> Monitor {
    Monitor {
        id: "fixture-display".into(),
        origin: [-1920, 0],
        size: [1920, 1080],
    }
}

fn selection() -> Selection {
    Selection::new(monitor(), [10, 14, 32, 24]).unwrap()
}

fn prepare(h: &mut Fixture, starter: crate::ui::recorder::ApprovedStarter) -> Registry {
    let directory = h.path("takes");
    std::fs::create_dir(&directory).unwrap();
    let registry = Registry::new(h.path("registry"));
    h.app.recording_recovery = Some(crate::recording_recovery::State::new(registry.clone()));
    h.app.recording_checkpoint_dir = Some(h.path("autosave"));
    super::super::choose_recording_directory(&mut h.app, directory);
    let mut runtime = std::mem::take(&mut h.app.automation);
    let access = &mut runtime.session.as_mut().unwrap().recording;
    access.select_fixture(&h.app, selection());
    access.fixture = Some((vec![monitor()], starter));
    h.app.automation = runtime;
    assert!(!h.app.automation.view().recording_approved);
    assert!(h.app.recording.is_none(), "choosing inputs is inert");
    registry
}

fn approved_grant(h: &mut Fixture, sequence: u64) -> U64 {
    super::super::approve_recording(&mut h.app);
    assert!(h.app.automation.view().recording_approved);
    let Ok(Outcome::Grants {
        recording: Some(grant),
        ..
    }) = h.rpc(request(sequence, None, Command::Grants {})).result
    else {
        panic!("explicit one-shot grant");
    };
    grant
}

fn frame(h: &mut Fixture) {
    frame_with(h, vec![]);
}

fn frame_with(h: &mut Fixture, events: Vec<egui::Event>) {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1040.0, 760.0),
        )),
        events,
        ..Default::default()
    };
    h.ctx
        .run_ui(input, |ui| h.app.show(ui))
        .drop_without_applying_deltas();
}

fn hidden_rpc(h: &mut Fixture, command: Request) -> Reply {
    h.submit(command);
    let mut input = egui::RawInput::default();
    input
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .minimized = Some(true);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let _ = h
            .ctx
            .run_logic(&input, |ctx| super::super::tick_hidden(&mut h.app, ctx));
        if let Ok(reply) = h.wire.as_ref().unwrap().replies.try_recv() {
            return reply.unwrap();
        }
        assert!(Instant::now() < deadline, "hidden approved take responds");
        thread::sleep(Duration::from_millis(2));
    }
}

fn wait_for(h: &mut Fixture, mut ready: impl FnMut(&Fixture) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        frame(h);
        if ready(h) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "state: {:?}",
            h.app.automation.view().recording_state
        );
        thread::sleep(Duration::from_millis(5));
    }
}

fn generated(
    settings: RecordingSettings,
    registry: Option<Registry>,
) -> (Box<Recorder>, ct_capture::recovery::SessionPaths) {
    assert_eq!(settings.source, CaptureSource::SelectedRegion(selection()));
    assert_eq!(settings.fps, 30);
    assert!(settings.microphone.is_none() && !settings.system_audio);
    assert!(!settings.keystrokes && !settings.hardware_encoding && settings.webcam.is_none());
    let lease = registry
        .expect("managed recording")
        .begin(&settings.output)
        .unwrap();
    let paths = lease.paths().clone();
    let mut writer = MediaWriter::create_recording(
        &paths.media,
        &[VideoStream {
            settings: VideoSettings {
                encoder: "ffv1".into(),
                width: 32,
                height: 24,
                frame_rate: ct_model::FrameRate::new(30, 1),
                rate: RateControl::Quality(0),
                keyframe_interval: Some(1),
                preset: None,
            },
            input: InputFormat::Rgba,
            title: Some(ct_model::media::stream_title::SCREEN.into()),
        }],
        &[],
    )
    .unwrap();
    for _ in 0..4 {
        writer
            .write_video_to(0, &[20, 100, 180, 255].repeat(32 * 24), 32, 24)
            .unwrap();
    }
    writer.finish().unwrap();
    let mut cursor =
        ct_model::cursor::CursorWriter::new(std::fs::File::create(&paths.cursor).unwrap(), 32, 24)
            .unwrap();
    cursor.flush().unwrap();
    let recorder = Recorder::device_free_fixture(
        Some(lease),
        paths.media.clone(),
        paths.cursor.clone(),
        |stopped| {
            while !stopped.load(Ordering::Acquire) {
                thread::sleep(Duration::from_millis(1));
            }
            Ok(4)
        },
    );
    (Box::new(recorder), paths)
}

fn state(reply: Reply, expected: RecordingState) -> U64 {
    match reply.result {
        Ok(Outcome::Recording { recording, state }) => {
            assert_eq!(state, expected);
            recording
        }
        other => panic!("expected {expected:?}, got {other:?}"),
    }
}

#[test]
fn approved_region_uses_one_take_and_real_pause_stop_and_checkpoint() {
    let mut h = Fixture::new();
    h.connect();
    let registry = prepare(
        &mut h,
        Box::new(|settings, camera, registry| {
            assert!(camera.is_none());
            Ok(generated(settings, registry).0)
        }),
    );
    let original = h.app.root_project().clone();
    let settings_before = serde_json::to_value(&h.app.settings).unwrap();
    let shared = document(&h);
    let unapproved = h.rpc(request(
        1,
        Some(shared.clone()),
        Command::RecordStart { grant: U64(999) },
    ));
    assert_eq!(unapproved.result.unwrap_err().code, Code::NotFound);
    let grant = approved_grant(&mut h, 2);
    assert!(
        registry.discover().unwrap().is_empty(),
        "approval creates no capture"
    );
    let start = request(3, Some(shared), Command::RecordStart { grant });
    let receipt = h.rpc(start.clone());
    let recording = state(receipt.clone(), RecordingState::Countdown);
    assert_eq!(h.rpc(start), receipt);
    assert!(!h.app.automation.view().recording_approved);
    wait_for(&mut h, |h| {
        h.app.automation.view().recording_state == Some(RecordingState::Recording)
    });
    let pause = |paused| Command::RecordSetPaused { recording, paused };
    state(h.rpc(request(4, None, pause(true))), RecordingState::Paused);
    state(h.rpc(request(5, None, pause(true))), RecordingState::Paused);
    state(
        h.rpc(request(6, None, pause(false))),
        RecordingState::Recording,
    );
    state(h.rpc(request(7, None, pause(true))), RecordingState::Paused);
    let unrelated = h.rpc(request(
        8,
        None,
        Command::RecordStop {
            recording: U64(recording.0 + 1),
        },
    ));
    assert_eq!(unrelated.result.unwrap_err().code, Code::NotFound);
    let stop = request(9, None, Command::RecordStop { recording });
    let receipt = hidden_rpc(&mut h, stop.clone());
    state(receipt.clone(), RecordingState::Retiring);
    wait_for(&mut h, |h| {
        h.app.automation.view().recording_state == Some(RecordingState::Completed)
    });
    assert_eq!(
        h.rpc(stop),
        receipt,
        "same sequence preserves the original receipt"
    );
    state(
        h.rpc(request(10, None, Command::RecordStop { recording })),
        RecordingState::Completed,
    );
    state(
        h.rpc(request(11, None, Command::RecordStatus { recording })),
        RecordingState::Completed,
    );
    assert!(
        registry.discover().unwrap().is_empty(),
        "checkpoint acknowledged the take"
    );
    assert_eq!(h.app.root_project().media.len(), 1);
    assert_eq!(
        serde_json::to_value(&h.app.settings).unwrap(),
        settings_before
    );
    let current = document(&h);
    let consumed = h.rpc(request(
        12,
        Some(current.clone()),
        Command::RecordStart { grant },
    ));
    assert_eq!(consumed.result.unwrap_err().code, Code::NotFound);
    assert!(
        h.app.state.quick_layout.is_some(),
        "ordinary post-recording layout remains available"
    );
    let blocked = h.rpc(request(13, Some(current.clone()), Command::Undo {}));
    assert_eq!(blocked.result.unwrap_err().code, Code::Busy);
    frame_with(
        &mut h,
        vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert!(h.app.state.quick_layout.is_none());
    assert!(matches!(
        h.rpc(request(14, Some(current), Command::Undo {})).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(h.app.root_project().media, original.media);
    assert_eq!(h.app.root_project().timeline, original.timeline);
    h.close();
}

#[test]
fn visible_approval_and_cancel_do_not_open_a_source() {
    if crate::isolated_ui_test::run() {
        return;
    }
    use egui_kittest::{
        Harness,
        kittest::{NodeT, Queryable},
    };
    let mut fixture = Fixture::new();
    fixture.connect();
    let registry = prepare(
        &mut fixture,
        Box::new(|_, _, _| panic!("approval must remain inert")),
    );
    fixture.app.automation.panel.open = true;
    ct_i18n::set_language(ct_i18n::Language::English);
    let mut h = Harness::builder()
        .with_size(egui::vec2(1280.0, 960.0))
        .build_ui_state(
            |ui, fixture: &mut Option<Fixture>| {
                fixture.as_mut().unwrap().app.show(ui);
            },
            Some(fixture),
        );
    let click = |h: &mut Harness<'_, Option<Fixture>>, key| {
        let label = ct_i18n::tr(key);
        let role = egui::accesskit::Role::Button;
        h.get_by_role_and_label(role, &label).scroll_to_me();
        h.step();
        let button = h.get_by_role_and_label(role, &label);
        assert!(!button.accesskit_node().is_disabled(), "enabled {key}");
        button.click_accesskit();
        h.step();
        h.step();
    };
    click(&mut h, "automation-recording-approve");
    assert!(
        h.state()
            .as_ref()
            .unwrap()
            .app
            .automation
            .view()
            .recording_approved
    );
    click(&mut h, "automation-recording-cancel");
    let mut fixture = h.state_mut().take().unwrap();
    assert!(matches!(
        fixture.rpc(request(1, None, Command::Grants {})).result,
        Ok(Outcome::Grants {
            recording: None,
            ..
        })
    ));
    assert!(registry.discover().unwrap().is_empty());
    assert!(fixture.app.recording.is_none());
    fixture.close();
}

#[test]
fn pipe_disconnect_preserves_late_startup_bytes_for_recovery() {
    let mut h = Fixture::new();
    h.connect();
    let (entered, opening) = mpsc::channel();
    let (release, hold) = mpsc::channel();
    let registry = prepare(
        &mut h,
        Box::new(move |settings, _, registry| {
            let (recorder, paths) = generated(settings, registry);
            entered.send(paths).unwrap();
            hold.recv_timeout(Duration::from_secs(10))
                .map_err(|error| RecorderError::Capture(error.to_string()))?;
            Ok(recorder)
        }),
    );
    let grant = approved_grant(&mut h, 1);
    let current = document(&h);
    state(
        h.rpc(request(2, Some(current), Command::RecordStart { grant })),
        RecordingState::Countdown,
    );
    let mut paths = None;
    wait_for(&mut h, |_| {
        paths = opening.try_recv().ok();
        paths.is_some()
    });
    let paths = paths.unwrap();
    let original = [
        std::fs::read(&paths.media).unwrap(),
        std::fs::read(&paths.cursor).unwrap(),
    ];
    let wire = h.wire.as_mut().unwrap();
    wire.stop.store(true, Ordering::Release);
    wire.requests = None;
    wait_for(&mut h, |h| {
        !h.app.automation.view().enabled
            && h.app.automation.view().recording_state == Some(RecordingState::Retiring)
    });
    assert!(
        h.app.automation.view().retiring,
        "late native owner still held"
    );
    release.send(()).unwrap();
    wait_for(&mut h, |h| {
        h.app.recording.is_none()
            && !h.app.automation.view().retiring
            && h.app.recording_recovery_open()
    });
    assert_eq!(std::fs::read(&paths.media).unwrap(), original[0]);
    assert_eq!(std::fs::read(&paths.cursor).unwrap(), original[1]);
    assert!(h.app.root_project().media.is_empty());
    assert_eq!(
        registry.discover().unwrap()[0].state,
        ct_capture::recovery::RecoveryState::Interrupted
    );
    h.close();
}
