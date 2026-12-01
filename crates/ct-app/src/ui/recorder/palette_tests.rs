//! The real bar view is exercised without creating a recorder or a native window.
use super::*;
use egui_kittest::{Harness, kittest::Queryable};

fn restore() -> RestoreInfo {
    RestoreInfo {
        hotkeys: None,
        pause_binding: None,
        stop_binding: None,
        marker_binding: None,
        window: None,
        observed_window: None,
        maximized: false,
        hwnd: None,
    }
}

#[test]
fn recording_controls_offer_accessible_command_search() {
    let restore = restore();
    let mut harness = Harness::builder()
        .with_size(vec2(720.0, BAR_SIZE[1]))
        .build_ui(move |ui| {
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                recording_controls(ui, &restore, false, None);
            });
        });
    harness.run();
    harness.get_by_role_and_label(egui::accesskit::Role::Button, &tr("action-command-palette"));
}

#[test]
fn countdown_uses_the_configured_palette_binding_inside_its_existing_window() {
    use crate::actions::Action;
    let mut harness = Harness::builder()
        .with_size(vec2(720.0, 400.0))
        .build_ui_state(
            |ui, app: &mut Option<EditorApp>| {
                let app = app.get_or_insert_with(|| {
                    let mut app = EditorApp::new(
                        ui.ctx(),
                        crate::settings::Settings {
                            language: Some(ct_i18n::Language::English),
                            ..Default::default()
                        },
                        None,
                        None,
                    );
                    app.settings
                        .shortcuts
                        .set(
                            Target::Action(Action::CommandPalette),
                            Some(Binding::from_shortcut(egui::KeyboardShortcut::new(
                                egui::Modifiers::COMMAND,
                                egui::Key::J,
                            ))),
                        )
                        .unwrap();
                    app.recording = Some(RecordingSession {
                        approved_take: None,
                        phase: Phase::Countdown {
                            until: Instant::now() + Duration::from_secs(3600),
                            settings: RecordingSettings {
                                source: CaptureSource::Monitor(1),
                                fps: 30,
                                microphone: None,
                                system_audio: false,
                                keystrokes: false,
                                hardware_encoding: false,
                                webcam: None,
                                output: PathBuf::from("never-recorded.mkv"),
                            },
                            camera: None,
                            starter: Some(window_start::managed_starter()),
                        },
                        restore: restore(),
                        levels: (0.0, 0.0),
                        discard_armed: None,
                        bar_width: 720.0,
                        bar_height: BAR_SIZE[1],
                        palette: Default::default(),
                        recording_since: None,
                        markers: Default::default(),
                        drawings: Default::default(),
                    });
                    app
                });
                show_bar(ui, app);
            },
            None,
        );
    harness.run_steps(3);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::J);
    harness.run_steps(3);
    harness.get_by_role_and_label(egui::accesskit::Role::TextInput, &tr("palette-placeholder"));
    let app = harness.state().as_ref().unwrap();
    assert!(
        app.state.palette.is_none(),
        "the editor palette must not own the recording bar"
    );
    assert!(matches!(
        app.recording.as_ref().unwrap().phase,
        Phase::Countdown { .. }
    ));
}

#[test]
fn searched_discard_uses_the_same_confirmation_and_stale_phase_guards() {
    use crate::ui::recorder_palette::{BarCommand as Command, Phase};
    assert_eq!(
        command_action(Command::Discard, Phase::Recording, None),
        Some(BarAction::ArmDiscard)
    );
    assert_eq!(
        command_action(
            Command::Discard,
            Phase::Recording,
            Some(Duration::from_millis(150))
        ),
        None
    );
    assert_eq!(
        command_action(
            Command::Discard,
            Phase::Recording,
            Some(Duration::from_millis(900))
        ),
        Some(BarAction::Discard)
    );
    assert_eq!(
        command_action(Command::Cancel, Phase::Countdown, None),
        Some(BarAction::Discard)
    );
    assert_eq!(
        command_action(Command::Cancel, Phase::Recording, None),
        None
    );
    assert_eq!(command_action(Command::Marker, Phase::Paused, None), None);
    assert_eq!(command_action(Command::Pause, Phase::Paused, None), None);
    assert_eq!(
        command_action(Command::Resume, Phase::Recording, None),
        None
    );
}

#[test]
fn held_enter_does_not_confirm_discard_after_the_confirmation_delay() {
    use crate::ui::recorder_palette::{self, BarCommand, Phase};
    let mut palette = recorder_palette::State::default();
    palette.open();
    palette.query = BarCommand::Discard.label();
    let mut harness = Harness::builder()
        .with_size(vec2(520.0, 340.0))
        .build_ui_state(
            |ui, data: &mut (recorder_palette::State, Option<Duration>, usize, Vec<bool>)| {
                data.3.extend(ui.input(|input| {
                    input
                        .events
                        .iter()
                        .filter_map(|event| match event {
                            egui::Event::Key {
                                key: egui::Key::Enter,
                                pressed: true,
                                repeat,
                                ..
                            } => Some(*repeat),
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                }));
                if let Some(command) =
                    recorder_palette::show(ui, &mut data.0, Phase::Recording, data.1.is_some())
                {
                    match command_action(command, Phase::Recording, data.1) {
                        Some(BarAction::ArmDiscard) => data.1 = Some(Duration::ZERO),
                        Some(BarAction::Discard) => data.2 += 1,
                        _ => {}
                    }
                }
            },
            (palette, None, 0, Vec::new()),
        );
    harness.run();
    harness.event(egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run();
    assert!(harness.ctx.input(|input| input.key_down(egui::Key::Enter)));
    assert_eq!(harness.state().3, [false]);
    assert_eq!(harness.state().1, Some(Duration::ZERO));
    assert_eq!(harness.state().2, 0);
    // The adapter's elapsed duration is supplied deterministically, after the
    // double-click guard but before its three-second confirmation expiration.
    harness.state_mut().1 = Some(Duration::from_millis(900));
    harness.event(egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: true,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run();
    assert_eq!(
        harness.state().3,
        [false, true],
        "egui must recognize a genuine held-key repeat"
    );
    assert_eq!(
        harness.state().2,
        0,
        "held Enter must never dispatch the destructive Discard action"
    );
    harness.event(egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run();
    harness.key_press(egui::Key::Enter);
    harness.run();
    assert_eq!(
        harness.state().2,
        1,
        "a released and newly pressed Enter can explicitly confirm"
    );
}

#[test]
fn held_space_on_focused_discard_never_confirms_without_a_distinct_press() {
    use crate::ui::recorder_palette::{self, BarCommand, Phase};
    let mut palette = recorder_palette::State::default();
    palette.open();
    palette.query = BarCommand::Discard.label();
    let mut harness = Harness::builder()
        .with_size(vec2(520.0, 340.0))
        .build_ui_state(
            |ui, data: &mut (recorder_palette::State, Option<Duration>, usize)| {
                if let Some(command) =
                    recorder_palette::show(ui, &mut data.0, Phase::Recording, data.1.is_some())
                {
                    match command_action(command, Phase::Recording, data.1) {
                        Some(BarAction::ArmDiscard) => data.1 = Some(Duration::ZERO),
                        Some(BarAction::Discard) => data.2 += 1,
                        _ => {}
                    }
                }
            },
            (palette, None, 0),
        );
    harness.run();
    harness.key_press(egui::Key::Tab);
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(egui::accesskit::Role::Button, &BarCommand::Discard.label())
            .is_focused(),
        "Tab focuses the actual discard result"
    );
    let key = |pressed, repeat| egui::Event::Key {
        key: egui::Key::Space,
        physical_key: None,
        pressed,
        repeat,
        modifiers: egui::Modifiers::NONE,
    };
    harness.event(key(true, false));
    harness.run();
    assert!(harness.ctx.input(|input| input.key_down(egui::Key::Space)));
    assert_eq!(harness.state().1, Some(Duration::ZERO));
    assert_eq!(harness.state().2, 0);
    // The key remains down while the native adapter's short double-click guard expires.
    harness.state_mut().1 = Some(Duration::from_millis(900));
    harness.event(key(true, true));
    harness.run();
    assert!(harness.ctx.input(|input| input.key_down(egui::Key::Space)));
    assert_eq!(
        harness.state().2,
        0,
        "held Space must not confirm discarding the take"
    );
    harness.event(key(false, false));
    harness.run();
    assert!(!harness.ctx.input(|input| input.key_down(egui::Key::Space)));
    harness.event(key(true, false));
    harness.run();
    assert_eq!(
        harness.state().2,
        1,
        "a distinct fresh press confirms normally"
    );
    harness.event(key(false, false));
    harness.run();
}
