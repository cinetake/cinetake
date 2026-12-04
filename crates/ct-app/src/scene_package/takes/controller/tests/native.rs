//! Actual app controls with a generated managed recorder; no device is opened.
use super::*;
use crate::ui::{recorder::RecorderDialog, recorder_webcam::WebcamSetup};
use ct_capture::{Recorder, RecordingSettings, recovery::Registry, win::MonitorInfo};
use ct_media::{InputFormat, MediaWriter, RateControl, VideoSettings, VideoStream};
use egui::accesskit::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use std::fs;

type H = Harness<'static, Option<EditorApp>>;
fn a(h: &H) -> &EditorApp {
    h.state().as_ref().unwrap()
}
fn am(h: &mut H) -> &mut EditorApp {
    h.state_mut().as_mut().unwrap()
}
fn click(h: &mut H, key: &str) {
    h.run_steps(3);
    let label = if key == "recorder-stop" {
        format!("{}  {}", egui_phosphor::regular::STOP, ct_i18n::tr(key))
    } else {
        ct_i18n::tr(key)
    };
    let node = h.get_by_role_and_label(Role::Button, &label);
    node.scroll_to_me();
    h.run_steps(2);
    let node = h.get_by_role_and_label(Role::Button, &label);
    assert!(
        !node.accesskit_node().is_disabled(),
        "enabled {key}: {:?}",
        a(h).takes.status
    );
    eprintln!("TAKE_UI_CLICK {key} {:?}", node.rect());
    node.click();
    h.run_steps(2);
}
fn until(h: &mut H, mut ready: impl FnMut(&H) -> bool) {
    let until = Instant::now() + Duration::from_secs(45);
    while !ready(h) {
        h.run_steps(1);
        assert!(
            Instant::now() < until,
            "take timeout: {:?}, native={:?}, workspace={}, busy={}, preview={:?}, reviewing={}, ready={}",
            a(h).takes.status,
            a(h).takes.native.as_ref().map(|n| n.state()),
            a(h).takes.workspace.is_some(),
            a(h).takes.is_busy(),
            a(h).takes
                .preview
                .as_ref()
                .map(|p| (p.diagnostic(), p.error())),
            a(h).takes.reviewing,
            a(h).takes.ready.is_some()
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    h.run_steps(3);
}
fn generated(settings: RecordingSettings, registry: Option<Registry>) -> Box<Recorder> {
    assert!(
        settings.microphone.is_none()
            && !settings.system_audio
            && settings.webcam.is_none()
            && !settings.keystrokes
    );
    let lease = registry
        .expect("managed fixture")
        .begin(&settings.output)
        .unwrap();
    let paths = lease.paths().clone();
    let mut writer = MediaWriter::create_recording(
        &paths.media,
        &[VideoStream {
            settings: VideoSettings {
                encoder: "ffv1".into(),
                width: 160,
                height: 90,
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
    for _ in 0..30 {
        writer
            .write_video_to(0, &[20, 100, 180, 255].repeat(160 * 90), 160, 90)
            .unwrap();
    }
    writer.finish().unwrap();
    let mut cursor =
        ct_model::cursor::CursorWriter::new(fs::File::create(&paths.cursor).unwrap(), 160, 90)
            .unwrap();
    cursor.flush().unwrap();
    Box::new(Recorder::device_free_fixture(
        Some(lease),
        paths.media,
        paths.cursor,
        |stopped| {
            while !stopped.load(Ordering::Acquire) {
                std::thread::sleep(Duration::from_millis(1));
            }
            Ok(30)
        },
    ))
}
fn inject(h: &mut H) {
    let mut defaults = recording_defaults(a(h)).unwrap().unwrap();
    defaults.countdown = false;
    let dialog = RecorderDialog::from_devices(
        &defaults,
        vec![MonitorInfo {
            index: 1,
            device: r"\\.\GENERATED".into(),
            name: "Generated display".into(),
            width: 160,
            height: 90,
            origin: [0, 0],
        }],
        vec![],
        vec![],
        WebcamSetup::from_devices(&defaults, vec![]),
    );
    am(h).takes.setup_fixture = Some(dialog);
    am(h).takes.starter_fixture = Some(Box::new(|settings, camera, registry| {
        assert!(camera.is_none());
        Ok(generated(settings, registry))
    }));
}
fn publish(h: &mut H, path: PathBuf) -> Vec<u8> {
    publish_count(h, path, 1)
}
fn publish_count(h: &mut H, path: PathBuf, expected_takes: usize) -> Vec<u8> {
    am(h).takes.form.destination = Some(path.clone());
    click(h, "take-session-prepare");
    until(h, |h| !a(h).takes.is_busy());
    assert!(a(h).takes.ready.is_some(), "{:?}", a(h).takes.status);
    assert!(a(h).takes.reviewing);
    assert_eq!(
        a(h).takes.ready.as_ref().unwrap().rows.len(),
        expected_takes
    );
    if path.file_name().unwrap() == "takes-v1.scenepkg" {
        h.render()
            .unwrap()
            .save(path.with_extension("before-preview.png"))
            .unwrap();
        click(h, "take-session-preview");
        assert!(
            a(h).takes.preview.is_some(),
            "preview must survive its opening click: {:?}",
            a(h).takes.status
        );
        until(h, |h| {
            a(h).takes
                .preview
                .as_ref()
                .is_some_and(|p| p.texture().is_some())
        });
        assert!(!a(h).takes.preview.as_ref().unwrap().sound_enabled());
        click(h, "scene-package-play");
        assert!(
            a(h).takes.preview.as_ref().unwrap().is_playing()
                || a(h).takes.preview.as_ref().unwrap().position() > Time::ZERO
        );
        click(h, "scene-package-pause");
        assert!(!a(h).takes.preview.as_ref().unwrap().is_playing());
        h.render()
            .unwrap()
            .save(path.with_extension("review.png"))
            .unwrap();
        let close = ct_i18n::tr("batch-close");
        h.get_all_by_role_and_label(Role::Button, &close)
            .find(|n| !n.accesskit_node().is_disabled())
            .expect("one active preview close")
            .click();
        h.run_steps(3);
        assert!(a(h).takes.preview.is_none());
    }
    // Consent is supplied programmatically; the actual Confirm widget publishes.
    am(h).takes.form.reviewed = true;
    click(h, "take-session-confirm");
    until(h, |h| !a(h).takes.is_busy());
    assert!(path.is_file(), "{:?}", a(h).takes.status);
    assert!(
        a(h).takes
            .session
            .as_ref()
            .unwrap()
            .snapshot()
            .pending
            .is_none()
    );
    fs::read(path).unwrap()
}
/// The review's own package check. The session panel behind the review has a
/// disabled button of the same name.
fn click_review(h: &mut H) {
    h.run_steps(3);
    let label = ct_i18n::tr("take-session-review");
    h.get_all_by_role_and_label(Role::Button, &label)
        .find(|n| !n.accesskit_node().is_disabled())
        .expect("one enabled package check in the review")
        .click();
    h.run_steps(2);
}
/// The declarations path of the actual review while the take workspace is open,
/// as INT-01 met it: a refused declaration neither fails preparation nor locks the
/// review, and corrected declarations are packaged again in place.
fn publish_declared(h: &mut H, path: PathBuf) -> Vec<u8> {
    am(h).takes.form.destination = Some(path.clone());
    am(h).takes.form.provenance = panel::Provenance::DeclaredNonSynthetic;
    am(h).takes.form.declarer.clear();
    click(h, "take-session-prepare");
    until(h, |h| !a(h).takes.is_busy());
    assert!(
        a(h).takes.workspace.is_some(),
        "the take workspace stays open"
    );
    assert!(
        a(h).takes.ready.is_some() && a(h).takes.reviewing,
        "{:?}",
        a(h).takes.status
    );
    assert!(
        a(h).takes.dirty_declarations,
        "the user's own entries are not packaged yet"
    );
    am(h).takes.form.reviewed = true;
    h.run_steps(3);
    let confirm = ct_i18n::tr("take-session-confirm");
    assert!(
        h.get_by_role_and_label(Role::Button, &confirm)
            .accesskit_node()
            .is_disabled()
    );
    let missing = ct_i18n::tr("take-session-declarer-required");
    h.get_by_label(&missing);
    click_review(h);
    assert!(!a(h).takes.is_busy(), "refused declarations start no job");
    assert_eq!(a(h).takes.status.as_deref(), Some(missing.as_str()));
    assert!(a(h).takes.ready.is_some() && a(h).takes.reviewing);
    am(h).takes.form.declarer = "Generated tester".into();
    // As the panel marks any edited declaration field.
    am(h).takes.dirty_declarations = true;
    click_review(h);
    until(h, |h| !a(h).takes.is_busy());
    assert!(
        a(h).takes.ready.is_some() && a(h).takes.reviewing,
        "{:?}",
        a(h).takes.status
    );
    assert!(!a(h).takes.dirty_declarations, "{:?}", a(h).takes.status);
    am(h).takes.form.reviewed = true;
    click(h, "take-session-confirm");
    until(h, |h| !a(h).takes.is_busy());
    assert!(path.is_file(), "{:?}", a(h).takes.status);
    let bytes = fs::read(path).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(
        text.contains("\"declaredNonSynthetic\"") && text.contains("Generated tester"),
        "the corrected declaration is the one published"
    );
    bytes
}
#[test]
#[ignore = "explicit generated managed recorder, GPU/codec and actual take UI; no devices"]
fn actual_guided_recording_checkpoint_edit_review_publish_and_a_b_a_reuse() {
    let root = tempfile::Builder::new()
        .prefix("ct-b4-app-")
        .tempdir_in(
            std::env::var_os("CT_TAKE_TEST_ROOT")
                .map(PathBuf::from)
                .unwrap_or_else(std::env::temp_dir),
        )
        .unwrap()
        .keep();
    eprintln!("CT_TAKE_TEST_ROOT={}", root.display());
    let folder = root.join("session");
    fs::create_dir(&folder).unwrap();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1400.0, 1100.0))
        .build_ui_state(
            move |ui, state: &mut Option<EditorApp>| {
                let app = state.get_or_insert_with(|| {
                    let mut app = EditorApp::new_without_playback(
                        ui.ctx(),
                        Settings {
                            language: Some(ct_i18n::Language::English),
                            ..Default::default()
                        },
                        None,
                        None,
                    );
                    app.recording_recovery = Some(crate::recording_recovery::State::new(
                        Registry::new(root.join("registry")),
                    ));
                    app.recording_checkpoint_dir = Some(root.join("recovery"));
                    app.takes.clock = clock;
                    open_owned(&mut app, ui.ctx(), folder.clone());
                    app.takes.selected_shot = Some("shot_1".into());
                    app.takes.sequence = None;
                    app
                });
                app.show(ui);
            },
            None,
        );
    h.run_steps(3);
    let settings = a(&h).settings.clone();
    click(&mut h, "take-session-new-workspace");
    let take = a(&h).takes.selected_take.clone().unwrap();
    let project_path = a(&h).doc.path.clone().unwrap();
    assert!(a(&h).root_project().media.is_empty());
    inject(&mut h);
    click(&mut h, "take-session-record-setup");
    assert!(a(&h).recording.is_none());
    assert!(
        a(&h).state.recorder_dialog.is_some(),
        "{:?}",
        a(&h).takes.status
    );
    // Setup is queued after the editor paint; paint its actual modal before query.
    h.run_steps(3);
    // Start has its existing record icon prefix, so query the exact rendered name.
    let start = format!(
        "{}  {}",
        egui_phosphor::regular::RECORD,
        ct_i18n::tr("recorder-start")
    );
    h.get_by_role_and_label(Role::Button, &start).click();
    h.run_steps(2);
    until(&mut h, |h| {
        a(h).takes
            .native
            .as_ref()
            .is_some_and(|n| n.state() == crate::automation::protocol::RecordingState::Recording)
    });
    assert_eq!(
        a(&h).takes.session.as_ref().unwrap().snapshot().takes[0]
            .recorded_at
            .as_deref(),
        Some("2026-11-06T08:01:10Z")
    );
    std::thread::sleep(Duration::from_millis(420));
    click(&mut h, "recorder-stop");
    until(&mut h, |h| {
        a(h).takes.state().is_some_and(|s| s.takes[0].completed) && !a(h).takes.is_busy()
    });
    assert!(!a(&h).doc.is_dirty());
    if a(&h).state.quick_layout.is_some() {
        click(&mut h, "quick-layout-skip");
    }
    assert_eq!(a(&h).settings, settings);
    let saved = Document::open(&project_path).unwrap();
    assert_eq!(saved.root_project(), a(&h).root_project());
    assert!(!saved.root_project().media.is_empty());
    let source_files = a(&h)
        .root_project()
        .media
        .iter()
        .map(|m| (m.path.clone(), fs::read(&m.path).unwrap()))
        .collect::<Vec<_>>();
    assert_eq!(a(&h).root_project().timeline.end(), Time::from_seconds(1.0));
    let root = project_path
        .ancestors()
        .nth(3)
        .unwrap()
        .parent()
        .unwrap()
        .to_owned();
    publish(&mut h, root.join("takes-v1.scenepkg"));
    let first = a(&h).takes.session.as_ref().unwrap().snapshot().takes[0].versions[0].clone();
    assert_eq!(first.version, 1);
    am(&mut h)
        .doc
        .editor
        .apply_root_edit("Generated visible edit", |p| {
            for track in &mut p.timeline.tracks {
                for clip in &mut track.clips {
                    clip.transform.scale = ct_model::Animatable::constant(0.5);
                }
            }
            Ok(())
        })
        .unwrap();
    publish_declared(&mut h, root.join("takes-v2.scenepkg"));
    let versions = &a(&h).takes.session.as_ref().unwrap().snapshot().takes[0].versions;
    assert_eq!(versions.len(), 2);
    assert_eq!(versions[1].version, 2);
    assert_ne!(versions[1].content.sha256, first.content.sha256);
    assert!(am(&mut h).doc.editor.undo());
    publish(&mut h, root.join("takes-return-a.scenepkg"));
    let state = a(&h).takes.session.as_ref().unwrap().snapshot();
    assert_eq!(state.takes[0].id, take);
    assert_eq!(state.takes[0].versions.len(), 2);
    assert_eq!(state.takes[0].versions[0].content, first.content);
    for (path, bytes) in source_files {
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
    assert_eq!(a(&h).settings, settings);
}

#[test]
#[ignore = "explicit generated managed publication and actual recovery controls; no devices"]
fn actual_recover_review_save_and_confirm_keeps_original_take_identity() {
    let root = tempfile::Builder::new()
        .prefix("ct-b4-recover-app-")
        .tempdir()
        .unwrap()
        .keep();
    eprintln!("CT_TAKE_RECOVERY_TEST_ROOT={}", root.display());
    let session_dir = root.join("session");
    fs::create_dir(&session_dir).unwrap();
    let registry = Registry::new(root.join("registry"));
    let mut h = Harness::builder()
        .with_size(egui::vec2(1400.0, 1100.0))
        .build_ui_state(
            move |ui, state: &mut Option<EditorApp>| {
                let app = state.get_or_insert_with(|| {
                    let mut app = EditorApp::new_without_playback(
                        ui.ctx(),
                        Settings {
                            language: Some(ct_i18n::Language::English),
                            show_tools: false,
                            ..Default::default()
                        },
                        None,
                        None,
                    );
                    app.recording_recovery =
                        Some(crate::recording_recovery::State::new(registry.clone()));
                    app.recording_checkpoint_dir = Some(root.join("recovery"));
                    open_owned(&mut app, ui.ctx(), session_dir.clone());
                    actions::new_workspace(&mut app, "shot_1").unwrap();
                    let id = app.takes.selected_take.clone().unwrap();
                    let output = recording_output(&app).unwrap().unwrap();
                    let session = app.takes.session.as_mut().unwrap();
                    recovery::bind_start(
                        session,
                        &id,
                        &output,
                        &session.paths(&id).unwrap().project,
                        &AtomicBool::new(false),
                    )
                    .unwrap();
                    session
                        .mark_started(&id, &clock(), &AtomicBool::new(false))
                        .unwrap();
                    // Generate the exact post-publication/ack crash precondition. No
                    // capture source is opened, and the empty edit file is not completion.
                    let recorder = generated(
                        RecordingSettings {
                            source: ct_capture::CaptureSource::Monitor(1),
                            fps: 30,
                            microphone: None,
                            system_audio: false,
                            keystrokes: false,
                            hardware_encoding: false,
                            webcam: None,
                            output,
                        },
                        Some(registry.clone()),
                    );
                    let publication = (*recorder).stop().unwrap().session.unwrap();
                    let guard = recovery::remember_publication(
                        session,
                        &id,
                        &publication,
                        &AtomicBool::new(false),
                    )
                    .unwrap();
                    publication.acknowledge().unwrap();
                    guard.validate_names().unwrap();
                    drop(guard);
                    drop(publication);
                    assert!(registry.discover().unwrap().is_empty());
                    assert!(!session.snapshot().takes[0].completed);
                    app.takes.sequence = None;
                    app
                });
                app.show(ui);
            },
            None,
        );
    h.run_steps(3);
    let identity = a(&h).takes.state().unwrap().takes[0].clone();
    let settings = a(&h).settings.clone();
    assert!(a(&h).root_project().media.is_empty());
    click(&mut h, "take-session-recover-take");
    until(&mut h, |h| {
        !a(h).takes.is_busy() && !a(h).is_placing_recording()
    });
    assert!(a(&h).takes.recovered.is_some(), "{:?}", a(&h).takes.status);
    assert!(!a(&h).takes.state().unwrap().takes[0].completed);
    assert!(!a(&h).root_project().media.is_empty());
    if a(&h).state.quick_layout.is_some() {
        click(&mut h, "quick-layout-skip");
    }
    assert!(a(&h).doc.is_dirty());
    assert!(
        h.get_by_role_and_label(Role::Button, &ct_i18n::tr("take-session-confirm-recovery"))
            .accesskit_node()
            .is_disabled()
    );
    am(&mut h).state.run(crate::actions::Action::SaveProject);
    h.run_steps(4);
    assert!(!a(&h).doc.is_dirty());
    let saved = a(&h).doc.path.clone().unwrap();
    let bytes = fs::read(&saved).unwrap();
    click(&mut h, "take-session-confirm-recovery");
    until(&mut h, |h| !a(h).takes.is_busy());
    let current = &a(&h).takes.state().unwrap().takes[0];
    assert!(current.completed, "{:?}", a(&h).takes.status);
    assert_eq!(current.id, identity.id);
    assert_eq!(current.number, identity.number);
    assert_eq!(current.recorded_at, identity.recorded_at);
    assert_eq!(fs::read(&saved).unwrap(), bytes);
    assert_eq!(a(&h).settings, settings);
    assert_eq!(
        Document::open(&saved).unwrap().root_project(),
        a(&h).root_project()
    );
}

mod original;
