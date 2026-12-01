//! Recording command views use synthetic phases and an empty microphone catalog.
use super::*;
use ct_app::ui::recorder_palette::{self, BarCommand, Phase, State};
use egui::accesskit::Role;

struct RecordingView {
    configured: bool,
    palette: State,
    phase: Phase,
    commands: Vec<BarCommand>,
}

pub fn recorder_flow() {
    let render_state = egui_kittest::wgpu::create_render_state(
        egui_kittest::wgpu::default_wgpu_setup(),
        Default::default(),
    );
    let mut state = State::default();
    state.open();
    let mut h = Harness::builder()
        .with_size(egui::vec2(520.0, 340.0))
        .with_step_dt(FRAME.as_secs_f32())
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
            render_state,
        ))
        .build_ui_state(
            |ui, view: &mut RecordingView| {
                if !view.configured {
                    ct_app::theme::apply(ui.ctx(), ThemeChoice::Dark);
                    view.configured = true;
                }
                egui::CentralPanel::default().show(ui, |ui| {
                    if let Some(command) =
                        recorder_palette::show(ui, &mut view.palette, view.phase, false)
                    {
                        view.commands.push(command);
                        match command {
                            BarCommand::Pause => view.phase = Phase::Paused,
                            BarCommand::Resume => view.phase = Phase::Recording,
                            _ => {}
                        }
                    }
                });
            },
            RecordingView {
                configured: false,
                palette: state,
                phase: Phase::Recording,
                commands: Vec::new(),
            },
        );
    ct_i18n::set_language(Language::English);
    h.run();
    h.get_by_role_and_label(Role::Button, &BarCommand::Pause.label())
        .click();
    h.run();
    assert_eq!(h.state().phase, Phase::Paused);
    assert_eq!(h.state().commands, [BarCommand::Pause]);
    h.state_mut().palette.open();
    h.run();
    assert!(
        h.get_by_role_and_label(Role::Button, &BarCommand::Marker.label())
            .accesskit_node()
            .is_disabled()
    );
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        ct_i18n::set_language(language);
        for (phase, name) in [(Phase::Recording, "recording"), (Phase::Paused, "paused")] {
            h.state_mut().phase = phase;
            h.state_mut().palette.open();
            h.run();
            for command in [BarCommand::Stop, BarCommand::Discard, BarCommand::Marker] {
                let rect = h
                    .get_by_role_and_label(Role::Button, &command.label())
                    .rect();
                assert!(
                    h.ctx.viewport_rect().contains_rect(rect),
                    "command remains inside the recording view: {command:?}"
                );
            }
            let directory =
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-screens");
            std::fs::create_dir_all(&directory).unwrap();
            h.render()
                .unwrap()
                .save(directory.join(format!("block3c-palette-{name}-{suffix}.png")))
                .unwrap();
        }
    }
    ct_i18n::set_language(Language::English);
    h.state_mut().palette.query = BarCommand::Resume.label();
    h.run();
    h.key_press(Key::Enter);
    h.run();
    assert_eq!(h.state().phase, Phase::Recording);
    assert_eq!(h.state().commands, [BarCommand::Pause, BarCommand::Resume]);
    h.state_mut().phase = Phase::Countdown;
    h.state_mut().palette.open();
    h.run();
    h.get_by_role_and_label(Role::Button, &BarCommand::Cancel.label());
    h.key_press(Key::Escape);
    h.run();
    assert!(!h.state().palette.is_open());
    assert_eq!(h.state().commands.len(), 2, "Escape only dismisses search");

    let pen = BarCommand::Drawing(recorder_palette::DrawingCommand::Mode(Some(
        ct_model::recording_drawing::DrawingTool::Pen,
    )));
    h.state_mut().phase = Phase::Recording;
    for language in [Language::English, Language::German, Language::Russian] {
        ct_i18n::set_language(language);
        h.state_mut().palette.open();
        h.run();
        let label = pen.label();
        h.event(egui::Event::Text(label.clone()));
        h.run();
        assert_eq!(h.state().palette.query, label);
        assert!(
            h.ctx
                .viewport_rect()
                .contains_rect(h.get_by_role_and_label(Role::Button, &label).rect())
        );
        let name = format!("phase13-recorder-palette-pen-{}.png", language.code());
        h.render()
            .unwrap()
            .save(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target/ui-screens")
                    .join(name),
            )
            .unwrap();
        let previous = h.state().commands.len();
        h.key_press(Key::Enter);
        h.run();
        assert_eq!(&h.state().commands[previous..], &[pen]);
        assert!(!h.state().palette.is_open());
    }
    ct_i18n::set_language(Language::English);
}

pub fn narration_flow() {
    use ct_app::ui::narration::{NarrationState, commands::Command};
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).state.narration = NarrationState::from_devices(Vec::new(), None);
    app(&mut h).state.active_tool = ct_app::ui::tools::Tool::Narration;
    h.run_idle();
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let original = app(&mut h).state.narration.mute_timeline;
    h.get_by_role_and_label(Role::CheckBox, &Command::ToggleMute.label())
        .click();
    h.run_idle();
    assert_eq!(app(&mut h).state.narration.mute_timeline, !original);
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_idle();
    app(&mut h).state.palette.as_mut().unwrap().query = Command::ToggleMute.label();
    h.run_idle();
    h.get_by_role_and_label(Role::Button, &Command::ToggleMute.label())
        .click();
    h.run_idle();
    assert_eq!(app(&mut h).state.narration.mute_timeline, original);
    for command in [Command::Start, Command::Stop] {
        assert!(!command.enabled(app(&mut h)));
        command.execute(app(&mut h));
    }
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    assert!(!ct_app::ui::narration::in_progress(app(&mut h)));
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        screenshot(&mut h, &format!("block3c-palette-narration-{suffix}"));
    }
}
