use super::*;

/// These geometry/lifecycle tests inspect paint commands without a renderer.
fn run(ctx: &Context, input: egui::RawInput, paint: impl FnMut(&mut Ui)) -> egui::FullOutput {
    let mut output = ctx.run_ui(input, paint);
    output.textures_delta.clear();
    output
}

pub(super) fn monitor() -> Monitor {
    Monitor {
        id: "display".into(),
        origin: [-1600, 100],
        size: [1600, 900],
    }
}

#[test]
fn invalid_monitor_open_reports_localized_guidance_without_opening_selector() {
    let ctx = Context::default();
    let mut state = State::default();
    let mut invalid = monitor();
    invalid.id.clear();
    let result = state.open(&ctx, invalid, [0, 0, 640, 360], None);
    assert_eq!(result, Err(tr("recorder-region-invalid-display")));
    assert!(!state.is_open());
    assert!(!state.owns_frame());
}

#[test]
fn a_too_thin_pointer_drag_shows_localized_guidance_and_disables_confirmation() {
    use egui_kittest::kittest::{NodeT, Queryable};

    let mut harness = egui_kittest::Harness::builder()
        .with_size(vec2(1600.0, 900.0))
        .build_ui_state(
            |ui, state: &mut (State, bool)| {
                if !state.1 {
                    state
                        .0
                        .open(ui.ctx(), monitor(), [20, 30, 640, 360], None)
                        .unwrap();
                    state.1 = true;
                }
                state.0.begin_frame();
                show(ui, &mut state.0);
            },
            (State::default(), false),
        );
    harness.run();
    let from = pos2(500.0, 500.0);
    let to = pos2(501.0, 700.0);
    harness.hover_at(from);
    harness.step();
    harness.event(egui::Event::PointerButton {
        pos: from,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    harness.step();
    harness.hover_at(to);
    harness.step();
    harness.event(egui::Event::PointerButton {
        pos: to,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    harness.run();
    assert!(harness.state().0.selection().is_none());
    assert!(harness.state().0.is_open());
    harness.get_by_label(&tr("recorder-region-invalid"));
    assert!(
        harness
            .get_by_role_and_label(egui::accesskit::Role::Button, &tr("recorder-region-use"))
            .accesskit_node()
            .is_disabled()
    );
}

fn frame(
    ctx: &Context,
    state: &mut State,
    input: egui::RawInput,
) -> (egui::FullOutput, Option<Result<Pick, String>>) {
    let mut result = None;
    let output = run(ctx, input, |ui| {
        state.begin_frame();
        result = show(ui, state);
    });
    (output, result)
}

#[test]
fn native_close_cancels_selection_then_restores_before_releasing_input() {
    let ctx = Context::default();
    let mut state = State::default();
    let _ = run(&ctx, Default::default(), |ui| {
        let ctx = ui.ctx();
        state
            .open(ctx, monitor(), [20, 30, 640, 360], None)
            .unwrap();
    });
    let mut input = egui::RawInput::default();
    input
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .events
        .push(egui::ViewportEvent::Close);
    let (output, result) = frame(&ctx, &mut state, input);
    assert!(result.is_none());
    assert!(
        state.is_open(),
        "egui restore commands must run before final native restoration"
    );
    let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
    assert!(commands.contains(&ViewportCommand::CancelClose));
    assert!(!commands.contains(&ViewportCommand::Close));
    assert!(commands.contains(&ViewportCommand::Decorations(true)));
    let (_, result) = frame(&ctx, &mut state, Default::default());
    assert!(
        result.is_none(),
        "cancel does not accept the initial rectangle"
    );
    assert!(!state.is_open());
    assert!(
        state.owns_frame(),
        "the exit click cannot reach editor controls"
    );
    state.begin_frame();
    assert!(!state.owns_frame());
}

#[test]
fn escape_cancels_without_changing_the_previous_region() {
    let ctx = Context::default();
    let mut state = State::default();
    let _ = run(&ctx, Default::default(), |ui| {
        state
            .open(ui.ctx(), monitor(), [20, 30, 640, 360], None)
            .unwrap()
    });
    let input = egui::RawInput {
        events: vec![egui::Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
        ..Default::default()
    };
    let (_, result) = frame(&ctx, &mut state, input);
    assert!(result.is_none());
    assert!(state.is_settling());
    let (_, result) = frame(&ctx, &mut state, Default::default());
    assert!(result.is_none());
    assert!(!state.is_open());
}

#[test]
fn reentry_preserves_the_original_window_and_monitor() {
    let ctx = Context::default();
    let mut state = State::default();
    let _ = run(&ctx, Default::default(), |ui| {
        let ctx = ui.ctx();
        state
            .open(ctx, monitor(), [20, 30, 640, 360], None)
            .unwrap();
        state
            .open(
                ctx,
                Monitor {
                    id: "other".into(),
                    origin: [0, 0],
                    size: [1920, 1080],
                },
                [0, 0, 1920, 1080],
                None,
            )
            .unwrap();
    });
    assert_eq!(state.selection().unwrap().monitor(), &monitor());
    assert_eq!(state.selection().unwrap().rect(), [20, 30, 640, 360]);
}

#[test]
fn one_confirmed_drag_replaces_the_draft_once_after_restoration() {
    let ctx = Context::default();
    let mut state = State::default();
    let _ = run(&ctx, Default::default(), |ui| {
        state
            .open(ui.ctx(), monitor(), [20, 30, 640, 360], None)
            .unwrap()
    });
    let selected = monitor()
        .drag([100.0, 120.0], [500.0, 400.0], 1.25, 6.0)
        .unwrap();
    let _ = run(&ctx, Default::default(), |ui| {
        state
            .session
            .as_mut()
            .unwrap()
            .finish(ui.ctx(), Some(Pick::Region(selected.clone())))
    });
    let (_, result) = frame(&ctx, &mut state, Default::default());
    assert_eq!(result.unwrap().unwrap(), Pick::Region(selected));
    let (_, result) = frame(&ctx, &mut state, Default::default());
    assert!(result.is_none());
}

#[test]
fn real_egui_pointer_drag_preserves_integer_pixels_at_native_dpi_times_zoom() {
    let scale = 1.875_f32;
    let mut harness = egui_kittest::Harness::builder()
        .with_size(vec2(1920.0 / scale, 1080.0 / scale))
        .build_ui_state(
            |ui, state: &mut (State, bool)| {
                if !state.1 {
                    state
                        .0
                        .open(
                            ui.ctx(),
                            Monitor {
                                id: "scaled".into(),
                                origin: [-1920, 0],
                                size: [1920, 1080],
                            },
                            [0, 0, 640, 360],
                            None,
                        )
                        .unwrap();
                    state.1 = true;
                }
                state.0.begin_frame();
                show(ui, &mut state.0);
            },
            (State::default(), false),
        );
    harness
        .input_mut()
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .native_pixels_per_point = Some(1.5);
    harness.ctx.set_zoom_factor(1.25);
    harness.run();
    // The harness does not receive a native resize event after egui changes zoom.
    // Supply the actual monitor-sized client bounds after that transition.
    harness.set_size(vec2(1920.0 / scale, 1080.0 / scale));
    harness.run();
    assert_eq!(harness.ctx.pixels_per_point(), scale);
    assert!(
        ((harness.ctx.viewport_rect().size() * scale) - vec2(1920.0, 1080.0))
            .abs()
            .max_elem()
            < 0.01
    );
    assert!(matches!(
        harness.state().0.session.as_ref().unwrap().phase,
        Phase::Choosing
    ));
    // Start below the controls; reversing the drag still exercises the same
    // integer pixel whose f32 logical coordinate rounds just below its boundary.
    let from = pos2(1403.0 / scale, 817.0 / scale);
    let to = pos2(123.0 / scale, 97.0 / scale);
    harness.hover_at(from);
    harness.step();
    harness.event(egui::Event::PointerButton {
        pos: from,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    harness.step();
    harness.hover_at(to);
    harness.step();
    harness.event(egui::Event::PointerButton {
        pos: to,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    harness.step();
    assert_eq!(
        harness.state().0.selection().unwrap().rect(),
        [123, 97, 1280, 720]
    );
}

#[test]
fn selector_controls_keep_readable_contrast_when_the_editor_uses_light_theme() {
    let ctx = Context::default();
    ctx.set_visuals(egui::Visuals::light());
    let mut state = State::default();
    // Match the smoke harness's frame clock so the Area's entrance fade settles.
    let mut time = 0.0;
    let mut input = || {
        time += 0.25;
        egui::RawInput {
            time: Some(time),
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1600.0, 900.0))),
            ..Default::default()
        }
    };
    let _ = run(&ctx, input(), |ui| {
        state
            .open(ui.ctx(), monitor(), [20, 30, 640, 360], None)
            .unwrap()
    });
    for _ in 0..3 {
        frame(&ctx, &mut state, input());
    }
    let (output, _) = frame(&ctx, &mut state, input());
    let labels = [
        tr("recorder-region-title"),
        tr("recorder-region-hint"),
        tr("recorder-region-use"),
    ];
    let mut found = Vec::new();
    fn inspect(shape: &egui::epaint::Shape, labels: &[String], out: &mut Vec<(String, Color32)>) {
        match shape {
            egui::epaint::Shape::Vec(shapes) => {
                for shape in shapes {
                    inspect(shape, labels, out)
                }
            }
            egui::epaint::Shape::Text(text) if labels.contains(&text.galley.job.text) => {
                let color = text.override_text_color.unwrap_or_else(|| {
                    let color = text.galley.job.sections[0].format.color;
                    if color == Color32::PLACEHOLDER {
                        text.fallback_color
                    } else {
                        color
                    }
                });
                out.push((text.galley.job.text.clone(), color));
            }
            _ => {}
        }
    }
    for shape in &output.shapes {
        inspect(&shape.shape, &labels, &mut found);
    }
    for label in labels {
        let (_, color) = found
            .iter()
            .find(|(text, _)| text == &label)
            .expect("control actually painted");
        assert!(
            color.r() > 150 && color.g() > 150 && color.b() > 150,
            "{label} is unreadable on dark selector panel: {color:?}"
        );
    }
    assert!(
        !ctx.global_style().visuals.dark_mode,
        "selector does not change the editor theme"
    );
}

#[test]
fn region_fallback_restores_pre_zoom_edges_and_never_reuses_a_stale_root_observation() {
    let ctx = Context::default();
    let mut state = State::default();
    let mut observation = window_observation::State::default();
    let _ = run(&ctx, Default::default(), |_| {});
    assert_eq!(ctx.zoom_factor(), 1.0);

    ctx.set_zoom_factor(1.5);
    let mut input = egui::RawInput::default();
    let root = input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
    root.native_pixels_per_point = Some(1.25);
    root.outer_rect = Some(Rect::from_min_size(pos2(-1560.0, 48.0), vec2(1264.0, 890.0)) / 1.25);
    root.inner_rect = Some(Rect::from_min_size(pos2(-1544.0, 84.0), vec2(1248.0, 840.0)) / 1.25);
    // The backend has recorded geometry at the old zoom during this input.
    observation.observe(&ctx, &input);
    let _ = run(&ctx, input, |ui| {
        assert_eq!(ui.ctx().pixels_per_point(), 1.875);
        state
            .open_observed(ui.ctx(), monitor(), [20, 30, 640, 360], None, &observation)
            .unwrap();
    });
    let mut later = egui::RawInput::default();
    let root = later.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
    root.native_pixels_per_point = Some(2.0);
    let cancelled = run(&ctx, later.clone(), |ui| {
        assert_eq!(ui.ctx().pixels_per_point(), 3.0);
        state.cancel(ui.ctx());
    });
    let commands = &cancelled.viewport_output[&egui::ViewportId::ROOT].commands;
    assert!(commands.contains(&ViewportCommand::OuterPosition(pos2(-520.0, 16.0))));
    assert!(commands.contains(&ViewportCommand::InnerSize(vec2(416.0, 280.0))));
    assert!(state.is_open(), "restoration still owns the viewport");
    assert!(frame(&ctx, &mut state, later.clone()).1.is_none());
    assert!(!state.is_open());

    // This direct caller has a newer root frame with its own geometry, but no
    // new backend hook. The last observation must not trump this input.
    let root = later.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
    root.outer_rect = Some(Rect::from_min_size(pos2(30.0, 40.0), vec2(380.0, 270.0)));
    root.inner_rect = Some(Rect::from_min_size(pos2(40.0, 50.0), vec2(360.0, 250.0)));
    let cancelled = run(&ctx, later, |ui| {
        state
            .open_observed(ui.ctx(), monitor(), [20, 30, 640, 360], None, &observation)
            .unwrap();
        state.cancel(ui.ctx());
    });
    let commands = &cancelled.viewport_output[&egui::ViewportId::ROOT].commands;
    assert!(commands.contains(&ViewportCommand::OuterPosition(pos2(30.0, 40.0))));
    assert!(commands.contains(&ViewportCommand::InnerSize(vec2(360.0, 250.0))));
}
