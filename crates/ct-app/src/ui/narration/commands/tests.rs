use super::*;

fn app() -> EditorApp {
    EditorApp::new(
        &egui::Context::default(),
        crate::settings::Settings {
            language: Some(ct_i18n::Language::English),
            ..Default::default()
        },
        None,
        None,
    )
}

#[test]
fn refreshing_a_catalog_never_replaces_an_explicit_missing_microphone() {
    let mut app = app();
    app.state.narration = super::super::NarrationState::from_devices(
        vec!["Selected microphone".into()],
        Some("Selected microphone".into()),
    );
    app.state
        .narration
        .select_microphone(Some("Selected microphone".into()));
    assert!(Command::Start.enabled(&app));
    let before = app.root_project().clone();
    let undo = app.doc.editor.undo_id();

    app.state.narration.apply_catalog(
        vec!["Different default microphone".into()],
        Some("Different default microphone".into()),
    );

    assert_eq!(
        app.state.narration.microphone.as_deref(),
        Some("Selected microphone")
    );
    assert!(!Command::Start.enabled(&app));
    assert!(app.state.narration.monitor.is_none());
    assert!(app.state.narration.session.is_none());
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    // Choosing Default is explicit; merely refreshing must not make that choice.
    app.state.narration.select_microphone(None);
    assert!(Command::Start.enabled(&app));
}

#[test]
fn refreshing_a_catalog_keeps_an_available_explicit_microphone() {
    let mut app = app();
    app.state.narration = super::super::NarrationState::from_devices(
        vec!["Selected microphone".into()],
        Some("Selected microphone".into()),
    );
    app.state
        .narration
        .select_microphone(Some("Selected microphone".into()));
    app.state.narration.apply_catalog(
        vec![
            "Different default microphone".into(),
            "Selected microphone".into(),
        ],
        Some("Different default microphone".into()),
    );
    assert_eq!(
        app.state.narration.microphone.as_deref(),
        Some("Selected microphone")
    );
    assert!(Command::Start.enabled(&app));
    assert!(app.state.narration.monitor.is_none());
    assert!(app.state.narration.session.is_none());
}

#[test]
fn command_queries_do_not_open_devices_and_start_requires_a_known_device() {
    let mut app = app();
    assert!(!Command::Start.enabled(&app));
    assert_eq!(
        Command::Start.disabled_hint(&app),
        ct_i18n::tr("narration-no-mic")
    );
    assert!(!Command::Stop.enabled(&app));
    assert!(Command::Refresh.enabled(&app));
    assert!(Command::ToggleMute.enabled(&app));
    Command::Start.execute(&mut app);
    assert!(app.state.narration.microphones.is_none());
    assert!(app.state.narration.monitor.is_none());
    assert!(app.state.narration.session.is_none());
    app.state.narration = super::super::NarrationState::from_devices(
        vec!["Known microphone".into()],
        Some("Known microphone".into()),
    );
    assert!(Command::Start.enabled(&app));
    app.state.narration.microphone = Some("Disconnected microphone".into());
    assert!(!Command::Start.enabled(&app));
    Command::Start.execute(&mut app);
    assert!(app.state.narration.session.is_none());
    assert!(!app.doc.is_dirty());
}

#[test]
fn locked_child_prevents_start_but_mute_is_workspace_state() {
    use ct_model::{Clip, ClipSource, Group, Time, Timeline};
    let mut app = app();
    app.state.narration = super::super::NarrationState::from_devices(
        vec!["Known microphone".into()],
        Some("Known microphone".into()),
    );
    let group = app
        .edit("Locked group", |project| {
            let mut child = Timeline::default();
            child.add_track(0);
            child.insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(2.0),
                    ClipSource::Color([40, 50, 60, 255]),
                    Time::ZERO,
                    None,
                ),
            )?;
            let group = project.timeline.insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(2.0),
                    ClipSource::Group(Box::new(Group::new(child))),
                    Time::ZERO,
                    Some(Time::from_seconds(2.0)),
                ),
            )?;
            project.timeline.tracks[0].locked = true;
            project
                .timeline
                .validate()
                .expect("valid locked-owner fixture");
            Ok(group)
        })
        .unwrap();
    crate::ui::groups::open(&mut app, group);
    assert_eq!(app.doc.editor.path(), &[group]);
    assert!(app.is_focused_scope_locked());
    assert_eq!(
        Command::Start.disabled_hint(&app),
        ct_i18n::tr("edit-error-locked")
    );
    let before = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    assert!(!Command::Start.enabled(&app));
    Command::Start.execute(&mut app);
    assert!(app.state.narration.session.is_none());
    let muted = app.state.narration.mute_timeline;
    Command::ToggleMute.execute(&mut app);
    assert_eq!(app.state.narration.mute_timeline, !muted);
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
}

#[test]
fn stop_dispatch_finishes_a_synthetic_take_and_cannot_start_another() {
    let mut app = app();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("synthetic.mka");
    let clock = ct_capture::RecordingClock::start();
    clock.pause();
    let (_sender, receiver) = crossbeam_channel::unbounded();
    let recorder =
        ct_capture::VoiceRecorder::from_blocks(receiver, 48_000, clock, path.clone()).unwrap();
    super::super::begin(&mut app, recorder);
    assert!(Command::Stop.enabled(&app));
    for command in [Command::Start, Command::Refresh, Command::ToggleMute] {
        assert!(!command.enabled(&app));
        command.execute(&mut app);
    }
    assert!(app.state.narration.session.is_some());
    Command::Stop.execute(&mut app);
    assert!(app.state.narration.session.is_none());
    assert!(
        !path.exists(),
        "an empty synthetic take creates no retained media"
    );
    assert!(!Command::Stop.enabled(&app));
    Command::Stop.execute(&mut app);
    assert!(!app.doc.is_dirty());
}
