//! Real Context passes, without a window, device or recording worker.

use super::*;
use egui::{Event, Key, Modifiers, ViewportInfo, pos2, vec2};

fn context(max_passes: usize) -> Context {
    let ctx = Context::default();
    ctx.options_mut(|o| o.max_passes = max_passes.try_into().unwrap());
    install(&ctx);
    ctx.run_ui(input(), |_| {}).drop_without_applying_deltas();
    ctx
}

fn input() -> RawInput {
    let mut input = RawInput::default();
    input
        .viewports
        .get_mut(&ViewportId::ROOT)
        .unwrap()
        .native_pixels_per_point = Some(1.25);
    input
}

fn child_input(child: ViewportId) -> RawInput {
    let mut input = input();
    input.viewport_id = child;
    input.viewports.insert(
        child,
        ViewportInfo {
            parent: Some(ViewportId::ROOT),
            native_pixels_per_point: Some(1.25),
            ..Default::default()
        },
    );
    input
}

fn plus() -> RawInput {
    let mut input = input();
    let modifiers = Modifiers {
        ctrl: true,
        command: true,
        ..Default::default()
    };
    input.events.push(Event::ModifiersChanged(modifiers));
    input.events.push(Event::Key {
        key: Key::Plus,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    });
    input
}

fn request() -> Request {
    Request {
        bounds: Some(Bounds::Physical {
            position: pos2(-600.0, 100.0),
            size: vec2(1600.0, 900.0),
            native_scale: 1.25,
        }),
        maximized: false,
    }
}

fn commands(output: FullOutput) -> Vec<ViewportCommand> {
    let commands = output.viewport_output[&ViewportId::ROOT].commands.clone();
    output.drop_without_applying_deltas();
    commands
}

fn assert_physical_bundle(commands: &[ViewportCommand], zoom: f32) {
    let [
        ViewportCommand::WindowLevel(egui::WindowLevel::Normal),
        ViewportCommand::Decorations(true),
        ViewportCommand::InnerSize(size),
        ViewportCommand::OuterPosition(position),
        ViewportCommand::Focus,
    ] = commands
    else {
        panic!("one complete restore bundle expected: {commands:?}")
    };
    let size = *size * (1.25 * zoom);
    let position = *position * (1.25 * zoom);
    assert!((size.x - 1600.0).abs() < 0.001 && (size.y - 900.0).abs() < 0.001);
    assert!((position.x + 600.0).abs() < 0.001 && (position.y - 100.0).abs() < 0.001);
}

#[test]
fn keyboard_zoom_and_discard_commit_one_bundle_at_the_final_scale() {
    let ctx = context(2);
    let mut passes = 0;
    let output = ctx.run_ui(plus(), |ui| {
        if passes == 0 {
            submit(ui.ctx(), request());
            ui.request_discard("exercise a real second UI pass");
        }
        passes += 1;
    });
    assert_eq!(passes, 2);
    assert!((ctx.zoom_factor() - 1.1).abs() < 0.0001);
    assert_physical_bundle(&commands(output), ctx.zoom_factor());
    assert!(commands(ctx.run_ui(input(), |_| {})).is_empty());
}

#[test]
fn the_last_allowed_pass_commits_even_if_discard_was_requested() {
    let ctx = context(1);
    let output = ctx.run_ui(plus(), |ui| {
        submit(ui.ctx(), request());
        ui.request_discard("the integration will not repeat at its limit");
    });
    assert_eq!(output.platform_output.num_completed_passes, 1);
    assert_eq!(ctx.zoom_factor(), 1.0, "the keyboard zoom is still pending");
    assert_physical_bundle(&commands(output), 1.0);
    assert!(commands(ctx.run_ui(input(), |_| {})).is_empty());
    assert!((ctx.zoom_factor() - 1.1).abs() < 0.0001);
}

#[test]
fn the_frame_pass_limit_is_not_replaced_by_a_mid_frame_option_change() {
    let ctx = context(2);
    let mut passes = 0;
    let output = ctx.run_ui(plus(), |ui| {
        if passes == 0 {
            submit(ui.ctx(), request());
            ui.ctx()
                .options_mut(|o| o.max_passes = 1.try_into().unwrap());
            ui.request_discard("run_ui already captured its two-pass limit");
        }
        passes += 1;
    });
    assert_eq!(passes, 2);
    assert_physical_bundle(&commands(output), ctx.zoom_factor());
}

#[test]
fn a_new_recording_cancels_the_bundle_retained_from_an_earlier_pass() {
    let ctx = context(2);
    let mut passes = 0;
    let output = ctx.run_ui(input(), |ui| {
        if passes == 0 {
            submit(ui.ctx(), request());
            ui.request_discard("leave the first restore uncommitted");
        } else {
            cancel(ui.ctx());
        }
        passes += 1;
    });
    assert_eq!(passes, 2);
    assert!(commands(output).is_empty());
}

#[test]
fn a_deferred_child_output_cannot_consume_the_root_restore() {
    let ctx = context(2);
    submit(&ctx, request());
    let child = ViewportId::from_hash_of("restore-deferred-child");
    let output = ctx.run_ui(child_input(child), |_| {});
    assert_eq!(
        ctx.viewport_id(),
        ViewportId::ROOT,
        "post-pass ID alone is misleading"
    );
    assert!(commands(output).is_empty());
    assert_physical_bundle(&commands(ctx.run_ui(input(), |_| {})), 1.0);
}

#[test]
fn nested_immediate_passes_keep_the_parent_request_until_its_own_output() {
    let ctx = context(2);
    // These are the actual nested Context begin/end operations used by immediate
    // viewport rendering, without creating native child windows.
    ctx.begin_pass(input());
    submit(&ctx, request());
    let child = ViewportId::from_hash_of("restore-immediate-child");
    ctx.begin_pass(child_input(child));
    let child_output = ctx.end_pass();
    assert_eq!(ctx.viewport_id(), ViewportId::ROOT);
    assert!(commands(child_output).is_empty());
    assert_physical_bundle(&commands(ctx.end_pass()), 1.0);
}

#[test]
fn fallback_and_legacy_bounds_keep_the_existing_mode_and_command_order() {
    let ctx = context(2);
    let output = ctx.run_ui(input(), |ui| {
        submit(
            ui.ctx(),
            Request {
                bounds: None,
                maximized: true,
            },
        );
    });
    assert_eq!(
        commands(output),
        vec![
            ViewportCommand::WindowLevel(egui::WindowLevel::Normal),
            ViewportCommand::Decorations(true),
            ViewportCommand::InnerSize(super::super::FALLBACK_SIZE.into()),
            ViewportCommand::Maximized(true),
            ViewportCommand::Focus,
        ]
    );
    let output = ctx.run_ui(input(), |ui| {
        submit(
            ui.ctx(),
            Request {
                bounds: Some(Bounds::Logical {
                    position: pos2(-40.0, 12.0),
                    size: vec2(800.0, 600.0),
                }),
                maximized: false,
            },
        );
    });
    assert_eq!(
        commands(output),
        vec![
            ViewportCommand::WindowLevel(egui::WindowLevel::Normal),
            ViewportCommand::Decorations(true),
            ViewportCommand::InnerSize(vec2(800.0, 600.0)),
            ViewportCommand::OuterPosition(pos2(-40.0, 12.0)),
            ViewportCommand::Focus,
        ]
    );
}

#[test]
fn a_later_request_replaces_the_old_one_without_duplicate_commands() {
    let ctx = context(2);
    let output = ctx.run_ui(input(), |ui| {
        submit(
            ui.ctx(),
            Request {
                bounds: None,
                maximized: true,
            },
        );
        submit(ui.ctx(), request());
    });
    assert_physical_bundle(&commands(output), 1.0);
}

#[test]
fn correcting_ui_zoom_keeps_the_previous_native_dpi_strategy() {
    let ctx = context(2);
    ctx.set_zoom_factor(1.5);
    let mut raw = input();
    raw.viewports
        .get_mut(&ViewportId::ROOT)
        .unwrap()
        .native_pixels_per_point = Some(2.0);
    let output = ctx.run_ui(raw, |ui| submit(ui.ctx(), request()));
    // Saved native scale remains the divisor; using the current 200% native DPI
    // here would introduce the held cross-monitor physical-bounds correction.
    assert_eq!(ctx.pixels_per_point(), 3.0);
    assert_physical_bundle(&commands(output), 1.5);
}

#[test]
fn invalid_legacy_bounds_use_only_the_existing_fallback_size() {
    for (position, size) in [
        (pos2(f32::NAN, 0.0), vec2(800.0, 600.0)),
        (pos2(0.0, 0.0), vec2(-1.0, 600.0)),
    ] {
        assert_fallback(Bounds::Logical { position, size });
    }
}

#[test]
fn overflow_or_underflow_after_dividing_physical_bounds_uses_fallback() {
    for bounds in [
        Bounds::Physical {
            position: pos2(f32::MAX, 0.0),
            size: vec2(800.0, 600.0),
            native_scale: 0.25,
        },
        Bounds::Physical {
            position: pos2(0.0, 0.0),
            size: vec2(f32::from_bits(1), 600.0),
            native_scale: 2.0,
        },
    ] {
        assert_fallback(bounds);
    }
}

fn assert_fallback(bounds: Bounds) {
    let ctx = context(2);
    let output = ctx.run_ui(input(), |ui| {
        submit(
            ui.ctx(),
            Request {
                bounds: Some(bounds),
                maximized: false,
            },
        )
    });
    assert_eq!(
        commands(output),
        vec![
            ViewportCommand::WindowLevel(egui::WindowLevel::Normal),
            ViewportCommand::Decorations(true),
            ViewportCommand::InnerSize(super::super::FALLBACK_SIZE.into()),
            ViewportCommand::Focus,
        ]
    );
}
