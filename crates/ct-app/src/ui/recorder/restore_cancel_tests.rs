//! Real Begin must cancel a deferred restore only after accepting the new source.

use super::*;
use ct_capture::win::window_target::WindowTargetError;
use egui::ViewportId;
use std::cell::Cell;

#[test]
fn rejected_begin_keeps_the_restore_retained_from_the_previous_pass() {
    check(false);
}

#[test]
fn accepted_begin_supersedes_the_restore_retained_from_the_previous_pass() {
    check(true);
}

fn check(ready: bool) {
    let ctx = Context::default();
    ctx.options_mut(|options| options.max_passes = 2.try_into().unwrap());
    let mut settings = crate::settings::Settings {
        language: Some(ct_i18n::Language::English),
        ..Default::default()
    };
    for target in [
        Target::RecorderPause,
        Target::RecorderStop,
        Target::RecorderMarker,
    ] {
        settings.shortcuts.set(target, None).unwrap();
    }
    let mut app = EditorApp::new_with_audio(&ctx, settings, None, None, || None);
    let before = app.settings.clone();
    // Settle egui's initial SetTheme. No capture-exclusion or monitor query occurs
    // because this generated app deliberately has no native HWND.
    ctx.run_ui(Default::default(), |_| {})
        .drop_without_applying_deltas();
    let camera_calls = Cell::new(0);
    let inspected = Cell::new(0);
    let mut result = None;
    let mut passes = 0;
    let mut output = ctx.run_ui(Default::default(), |ui| {
        if passes == 0 {
            restore_commands::submit(
                ui.ctx(),
                restore_commands::Request {
                    bounds: None,
                    maximized: false,
                },
            );
            ui.request_discard("keep the restore pending until the next UI pass");
        } else {
            result = Some(begin(
                ui.ctx(),
                &mut app,
                RecordingSettings {
                    source: CaptureSource::Window(202),
                    fps: 30,
                    microphone: None,
                    system_audio: false,
                    keystrokes: false,
                    hardware_encoding: false,
                    webcam: None,
                    output: "unused-restore-cancel-fixture.mkv".into(),
                },
                true,
                false,
                || {
                    camera_calls.set(camera_calls.get() + 1);
                    None
                },
                |handle| {
                    assert_eq!(handle, 202);
                    inspected.set(inspected.get() + 1);
                    if ready {
                        Ok(())
                    } else {
                        Err(WindowTargetError::Minimized)
                    }
                },
            ));
        }
        passes += 1;
    });
    assert_eq!(passes, 2);
    assert_eq!(inspected.get(), 1);
    assert_eq!(camera_calls.get(), usize::from(ready));
    assert_eq!(
        result.unwrap(),
        if ready {
            Ok(())
        } else {
            Err(WindowTargetError::Minimized)
        }
    );
    if ready {
        assert!(matches!(
            app.recording.as_ref().map(|session| &session.phase),
            Some(Phase::Countdown { .. })
        ));
    } else {
        assert!(app.recording.is_none());
    }
    assert_eq!(app.settings, before);
    assert!(!app.doc.is_dirty());
    assert!(!app.doc.editor.can_undo());
    let commands = output
        .viewport_output
        .remove(&ViewportId::ROOT)
        .unwrap()
        .commands;
    output.drop_without_applying_deltas();
    let expected = if ready {
        vec![
            ViewportCommand::Decorations(false),
            ViewportCommand::InnerSize(BAR_SIZE.into()),
            ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop),
        ]
    } else {
        vec![
            ViewportCommand::WindowLevel(egui::WindowLevel::Normal),
            ViewportCommand::Decorations(true),
            ViewportCommand::InnerSize(FALLBACK_SIZE.into()),
            ViewportCommand::Focus,
        ]
    };
    assert_eq!(
        commands, expected,
        "the whole final command sequence matters"
    );
    let output = ctx.run_ui(Default::default(), |_| {});
    assert!(
        output.viewport_output[&ViewportId::ROOT]
            .commands
            .is_empty()
    );
    output.drop_without_applying_deltas();
}
