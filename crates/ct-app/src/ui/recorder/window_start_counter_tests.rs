//! Additional controls for rejected Begin and typed UI diagnostics; no native target.
use super::*;

#[test]
fn typed_window_errors_remain_localized_through_interruption() {
    ct_i18n::set_language(ct_i18n::Language::English);
    for (reason, expected) in [
        (
            WindowTargetError::Missing,
            "The selected window is no longer available. Choose another window.",
        ),
        (
            WindowTargetError::Minimized,
            "The selected window is minimized. Restore it, then try again.",
        ),
    ] {
        let direct = RecorderError::WindowTarget(reason);
        assert_eq!(error_text(&direct), expected);
        let wrapped = RecorderError::Interrupted {
            frames: 3,
            error: Box::new(direct),
        };
        assert_eq!(error_text(&wrapped), expected);
    }
    let other = RecorderError::Capture("generated native failure".into());
    assert_eq!(error_text(&other), other.to_string());
}

#[test]
fn rejected_begin_can_retry_the_same_restored_window_and_dialog() {
    let ctx = Context::default();
    let mut app = app(&ctx);
    app.player.play();
    let before = app.settings.clone();
    let defaults = crate::settings::RecordingDefaults {
        source: crate::settings::RecordingSource::Window,
        microphone: false,
        system_audio: false,
        camera: false,
        ..Default::default()
    };
    let mut dialog = RecorderDialog::from_devices(
        &defaults,
        Vec::new(),
        [101, 202]
            .into_iter()
            .map(|handle| WindowInfo {
                handle,
                title: "Same editor title".into(),
                process: "same-editor.exe".into(),
            })
            .collect(),
        Vec::new(),
        WebcamSetup::from_devices(&defaults, Vec::new()),
    );
    dialog.window = Some(202);
    // This only filters an injected catalog; app.window_handle remains None so
    // neither attempt can call native window-affinity or control functions.
    dialog.exclude_owner_window(Some(101));
    let original = dialog.settings(PathBuf::from("unused.mkv")).unwrap();
    let minimized = Cell::new(true);
    let inspected = Cell::new(0);
    let transferred = Cell::new(0);
    let mut result = Ok(());
    let mut first_output = ctx.run_ui(Default::default(), |ui| {
        let ctx = ui.ctx();
        result = super::super::super::begin(
            ctx,
            &mut app,
            original.clone(),
            true,
            false,
            || {
                transferred.set(transferred.get() + 1);
                None
            },
            |handle| {
                assert_eq!(handle, 202);
                inspected.set(inspected.get() + 1);
                if minimized.get() {
                    Err(WindowTargetError::Minimized)
                } else {
                    Ok(())
                }
            },
        );
    });
    first_output.textures_delta.clear();
    assert_eq!(result, Err(WindowTargetError::Minimized));
    assert!(app.recording.is_none());
    assert!(app.player.is_playing());
    assert_eq!(transferred.get(), 0);
    assert_eq!(inspected.get(), 1);
    assert_eq!(
        dialog.settings(PathBuf::from("unused.mkv")).unwrap(),
        original
    );
    assert_eq!(dialog.windows.len(), 1);

    // The same chosen HWND becomes ready; no cached error may veto this attempt.
    minimized.set(false);
    let mut second_output = ctx.run_ui(Default::default(), |ui| {
        let ctx = ui.ctx();
        result = super::super::super::begin(
            ctx,
            &mut app,
            dialog.settings(PathBuf::from("unused.mkv")).unwrap(),
            true,
            false,
            || {
                transferred.set(transferred.get() + 1);
                None
            },
            |handle| {
                assert_eq!(handle, 202);
                inspected.set(inspected.get() + 1);
                if minimized.get() {
                    Err(WindowTargetError::Minimized)
                } else {
                    Ok(())
                }
            },
        );
    });
    second_output.textures_delta.clear();
    assert_eq!(result, Ok(()));
    let session = app.recording.take().unwrap();
    assert!(matches!(session.phase, Phase::Countdown { settings, .. }
        if settings == original));
    assert_eq!(transferred.get(), 1);
    assert_eq!(inspected.get(), 2);
    assert_eq!(app.settings, before);
    assert!(!app.doc.is_dirty());
    assert!(!app.doc.editor.can_undo());
}

#[test]
fn missing_window_is_rejected_even_without_a_countdown() {
    rejected_without_countdown(WindowTargetError::Missing);
}

#[test]
fn minimized_window_is_rejected_even_without_a_countdown() {
    rejected_without_countdown(WindowTargetError::Minimized);
}

fn rejected_without_countdown(reason: WindowTargetError) {
    let ctx = Context::default();
    let mut app = app(&ctx);
    app.player.play();
    let before = app.settings.clone();
    let transferred = Cell::new(false);
    let mut result = Ok(());
    let mut output = ctx.run_ui(Default::default(), |ui| {
        let ctx = ui.ctx();
        result = super::super::super::begin(
            ctx,
            &mut app,
            settings(PathBuf::from("unused.mkv")),
            false,
            false,
            || {
                transferred.set(true);
                None
            },
            |_| Err(reason),
        );
    });
    output.textures_delta.clear();
    assert_eq!(result, Err(reason));
    assert!(!transferred.get());
    assert!(app.recording.is_none());
    assert!(app.player.is_playing());
    assert_eq!(app.settings, before);
    let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
    assert!(!commands.iter().any(|command| matches!(
        command,
        ViewportCommand::InnerSize(_)
            | ViewportCommand::Decorations(_)
            | ViewportCommand::WindowLevel(_)
            | ViewportCommand::OuterPosition(_)
    )));
}
