//! Actual Starting failures use generated work, without native hooks or sources.

use super::*;
use ct_capture::win::{InputHookError, InputHookKind};

#[test]
fn mouse_hook_startup_failure_restores_once_without_creating_a_recording() {
    check_failure(
        InputHookError::Install {
            kind: InputHookKind::Mouse,
            code: 1404,
        },
        "Could not start mouse input logging (Windows error 1404).",
        false,
    );
}

#[test]
fn requested_keyboard_hook_failure_remains_localized_through_interruption() {
    check_failure(
        InputHookError::Install {
            kind: InputHookKind::Keyboard,
            code: 5,
        },
        "Could not start keystroke logging (Windows error 5).",
        true,
    );
}

#[test]
fn hook_worker_ending_before_readiness_restores_once_without_recording() {
    check_failure(
        InputHookError::WorkerStopped,
        "Input logging stopped before it was ready.",
        true,
    );
}

fn check_failure(error: InputHookError, expected: &str, interrupted: bool) {
    struct Release(Option<mpsc::Sender<()>>);
    impl Drop for Release {
        fn drop(&mut self) {
            if let Some(sender) = self.0.take() {
                let _ = sender.send(());
            }
        }
    }
    let (release_tx, release_rx) = mpsc::channel();
    let release = Release(Some(release_tx));
    let calls = Arc::new(AtomicUsize::new(0));
    let called = calls.clone();
    let keyboard = matches!(
        error,
        InputHookError::Install {
            kind: InputHookKind::Keyboard,
            ..
        }
    );
    let ctx = Context::default();
    let mut app = fixture::app_for_context(
        &ctx,
        Instant::now(),
        Box::new(move |settings, camera, registry| {
            assert_eq!(settings.keystrokes, keyboard);
            assert!(camera.is_none() && registry.is_none());
            called.fetch_add(1, Ordering::SeqCst);
            // Sender drop also releases the generated worker after an assertion failure.
            let _ = release_rx.recv_timeout(Duration::from_secs(5));
            let error = RecorderError::InputHook(error);
            Err(if interrupted {
                RecorderError::Interrupted {
                    frames: 0,
                    error: Box::new(error),
                }
            } else {
                error
            })
        }),
    );
    let Phase::Countdown { settings, .. } = &mut app.recording.as_mut().unwrap().phase else {
        unreachable!("fixture starts in Countdown");
    };
    settings.keystrokes = keyboard;
    let project = app.root_project().clone();
    let settings = app.settings.clone();
    let mut commands = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(3);
    while calls.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
        commands.extend(frame(&ctx, &mut app));
        std::thread::yield_now();
    }
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "the real countdown dispatched the starter"
    );
    assert!(matches!(
        app.recording.as_ref().map(|s| &s.phase),
        Some(Phase::Starting(_))
    ));
    assert!(app.state.notice.is_none());
    assert!(!commands.contains(&ViewportCommand::Focus));
    drop(release);

    let deadline = Instant::now() + Duration::from_secs(5);
    while app.recording.is_some() && Instant::now() < deadline {
        commands.extend(frame(&ctx, &mut app));
        assert!(!matches!(
            app.recording.as_ref().map(|s| &s.phase),
            Some(Phase::Recording(_))
        ));
        std::thread::yield_now();
    }
    assert!(app.recording.is_none(), "typed startup failure must settle");
    for expected in [
        ViewportCommand::WindowLevel(egui::WindowLevel::Normal),
        ViewportCommand::Decorations(true),
        ViewportCommand::InnerSize(FALLBACK_SIZE.into()),
        ViewportCommand::Focus,
    ] {
        assert_eq!(
            commands
                .iter()
                .filter(|command| **command == expected)
                .count(),
            1
        );
    }
    assert!(!commands.contains(&ViewportCommand::Close));
    let notice = app
        .state
        .notice
        .as_ref()
        .expect("one terminal failure notice");
    assert!(notice.is_error);
    assert_eq!(
        notice.text,
        ct_i18n::tr!("recorder-failed", error = expected)
    );
    let since = notice.since;
    let text = notice.text.clone();
    for _ in 0..3 {
        assert!(frame(&ctx, &mut app).is_empty());
        assert_eq!(app.state.notice.as_ref().unwrap().since, since);
        assert_eq!(app.state.notice.as_ref().unwrap().text, text);
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(app.root_project(), &project);
    assert_eq!(app.settings, settings);
    assert!(!app.doc.is_dirty() && !app.doc.editor.can_undo());
    assert!(app.media.entries().is_empty());
    assert!(app.recording_registry().is_none() && app.window_handle.is_none());
}

fn frame(ctx: &Context, app: &mut EditorApp) -> Vec<ViewportCommand> {
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(720.0, 180.0),
            )),
            ..Default::default()
        },
        |ui| {
            if app.recording.is_some() {
                app.show(ui);
            }
        },
    );
    let commands = std::mem::take(
        &mut output
            .viewport_output
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .commands,
    );
    output.drop_without_applying_deltas();
    commands
}
