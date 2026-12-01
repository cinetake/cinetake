//! Real EditorApp hook and egui passes, without opening an audio or native device.

use super::*;
use crate::app::EditorApp;
use egui::{pos2, vec2};

mod fixture;
mod monitor;
use fixture::*;

#[test]
fn pending_zoom_in_keeps_the_backend_physical_bounds() {
    check_pending_zoom(1.0, 1.25);
}

#[test]
fn pending_zoom_out_keeps_negative_desktop_coordinates() {
    check_pending_zoom(1.5, 0.75);
}

fn check_pending_zoom(previous: f32, next: f32) {
    let (ctx, mut app) = setup(previous);
    ctx.set_zoom_factor(next);
    let mut raw = input(1.25, previous);
    hook(&mut app, &ctx, &mut raw);
    let mut observed = None;
    let output = ctx.run_ui(raw, |ui| {
        assert_eq!(ui.ctx().zoom_factor(), next);
        observed = app.window_observation.capture(ui.ctx());
    });
    assert_no_commands(&output);
    assert_bounds(observed.unwrap(), previous);
}

#[test]
fn unchanged_zoom_is_a_physical_bounds_and_mode_control() {
    let (ctx, mut app) = setup(1.25);
    let mut raw = input(1.25, 1.25);
    let viewport = raw.viewports.get_mut(&ViewportId::ROOT).unwrap();
    viewport.maximized = Some(true);
    viewport.minimized = Some(false);
    viewport.fullscreen = None;
    hook(&mut app, &ctx, &mut raw);
    let output = ctx.run_ui(raw, |ui| {
        let snapshot = app.window_observation.capture(ui.ctx()).unwrap();
        assert_bounds(snapshot, 1.25);
        assert_eq!(snapshot.maximized, Some(true));
        assert_eq!(snapshot.minimized, Some(false));
        assert_eq!(snapshot.fullscreen, None);
    });
    assert_no_commands(&output);
}

#[test]
fn repeated_ui_passes_do_not_create_native_observations() {
    let (ctx, mut app) = setup(1.0);
    let mut raw = input(1.25, 1.0);
    hook(&mut app, &ctx, &mut raw);
    let mut snapshots = Vec::new();
    let output = ctx.run_ui(raw, |ui| {
        snapshots.push(app.window_observation.capture(ui.ctx()).unwrap());
        if snapshots.len() == 1 {
            ui.ctx().set_zoom_factor(1.5);
            ui.ctx()
                .request_discard("exercise a second pass without new native input");
        }
    });
    assert_eq!(snapshots.len(), 2);
    assert_eq!(snapshots[0].generation, snapshots[1].generation);
    assert_eq!(snapshots[0].outer, snapshots[1].outer);
    assert_eq!(snapshots[0].inner, snapshots[1].inner);
    assert_bounds(snapshots[1], 1.0);
    assert_no_commands(&output);
}

#[test]
fn child_input_with_a_cached_root_entry_cannot_replace_the_root_observation() {
    let (ctx, mut app) = setup(1.0);
    let mut raw = input(1.25, 1.0);
    hook(&mut app, &ctx, &mut raw);
    let first = app.window_observation.capture(&ctx).unwrap();
    let mut child = input(2.0, 1.0);
    child.viewport_id = ViewportId::from_hash_of("observation-child");
    child
        .viewports
        .insert(child.viewport_id, Default::default());
    child
        .viewports
        .get_mut(&ViewportId::ROOT)
        .unwrap()
        .outer_rect = Some(Rect::from_min_size(pos2(900.0, 700.0), vec2(300.0, 200.0)));
    hook(&mut app, &ctx, &mut child);
    assert_eq!(app.window_observation.capture(&ctx), Some(first));
    let child_id = child.viewport_id;
    let output = ctx.run_ui(child, |ui| {
        assert_eq!(app.window_observation.capture(ui.ctx()), None);
    });
    assert!(
        output.viewport_output[&ViewportId::ROOT]
            .commands
            .is_empty()
    );
    assert!(
        matches!(
            output.viewport_output[&child_id].commands.as_slice(),
            [egui::ViewportCommand::SetTheme(_)]
        ),
        "only the child's initial native theme command is expected"
    );
    output.drop_without_applying_deltas();
    let output = ctx.run_ui(raw, |ui| {
        assert_eq!(app.window_observation.capture(ui.ctx()), Some(first));
    });
    assert_no_commands(&output);
}

#[test]
fn fresh_root_input_replaces_pending_logic_only_geometry() {
    let (ctx, mut app) = setup(1.0);
    let mut pending = input(2.0, 1.0);
    pending
        .viewports
        .get_mut(&ViewportId::ROOT)
        .unwrap()
        .inner_rect = Some(Rect::from_min_size(pos2(10.0, 20.0), vec2(40.0, 30.0)));
    hook(&mut app, &ctx, &mut pending);
    let previous_generation = app.window_observation.capture(&ctx).unwrap().generation;
    // This is eframe::Integration::prepare_raw_input's actual public merge API.
    pending.append(input(1.25, 1.0));
    hook(&mut app, &ctx, &mut pending);
    let output = ctx.run_ui(pending, |ui| {
        let snapshot = app.window_observation.capture(ui.ctx()).unwrap();
        assert_eq!(snapshot.generation, previous_generation + 1);
        assert_bounds(snapshot, 1.0);
    });
    assert_no_commands(&output);
}

#[test]
fn a_missing_root_or_missing_bounds_invalidates_the_previous_sample() {
    let (ctx, mut app) = setup(1.0);
    for missing in 0..3 {
        let mut valid = input(1.25, 1.0);
        hook(&mut app, &ctx, &mut valid);
        assert!(app.window_observation.capture(&ctx).is_some());
        let mut raw = input(1.25, 1.0);
        match missing {
            0 => {
                raw.viewports.remove(&ViewportId::ROOT);
            }
            1 => raw.viewports.get_mut(&ViewportId::ROOT).unwrap().outer_rect = None,
            _ => raw.viewports.get_mut(&ViewportId::ROOT).unwrap().inner_rect = None,
        }
        hook(&mut app, &ctx, &mut raw);
        assert_eq!(app.window_observation.capture(&ctx), None);
    }
}

#[test]
fn invalid_scale_and_geometry_cannot_become_a_window_snapshot() {
    let (ctx, mut app) = setup(1.0);
    for scale in [
        None,
        Some(0.0),
        Some(-1.0),
        Some(f32::NAN),
        Some(f32::INFINITY),
    ] {
        let mut raw = input(1.25, 1.0);
        raw.viewports
            .get_mut(&ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = scale;
        hook(&mut app, &ctx, &mut raw);
        assert!(app.window_observation.capture(&ctx).is_none());
    }
    for rect in [
        Rect::from_min_size(pos2(f32::NAN, 0.0), vec2(10.0, 20.0)),
        Rect::from_min_size(pos2(0.0, 0.0), vec2(f32::INFINITY, 20.0)),
        Rect::from_min_size(pos2(0.0, 0.0), vec2(0.0, 20.0)),
        Rect::from_min_size(pos2(0.0, 0.0), vec2(-10.0, 20.0)),
    ] {
        let mut raw = input(1.25, 1.0);
        raw.viewports.get_mut(&ViewportId::ROOT).unwrap().inner_rect = Some(rect);
        hook(&mut app, &ctx, &mut raw);
        assert!(app.window_observation.capture(&ctx).is_none());
    }
    for zoom in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        ctx.options_mut(|options| options.zoom_factor = zoom);
        let mut raw = input(1.25, 1.0);
        hook(&mut app, &ctx, &mut raw);
        assert!(app.window_observation.capture(&ctx).is_none());
    }
}

#[test]
fn physical_edges_round_to_nearest_pixels_with_signed_ties() {
    let (ctx, mut app) = setup(1.0);
    let mut raw = input(1.0, 1.0);
    raw.viewports.get_mut(&ViewportId::ROOT).unwrap().outer_rect =
        Some(Rect::from_min_max(pos2(-100.5, 20.49), pos2(1000.5, 700.5)));
    hook(&mut app, &ctx, &mut raw);
    let output = ctx.run_ui(raw, |ui| {
        assert_eq!(
            app.window_observation.capture(ui.ctx()).unwrap().outer,
            Rect::from_min_max(pos2(-101.0, 20.0), pos2(1001.0, 701.0))
        );
    });
    assert_no_commands(&output);
}

#[test]
fn a_new_ui_frame_without_a_root_hook_cannot_reuse_old_bounds() {
    let (ctx, mut app) = setup(1.0);
    let mut raw = input(1.25, 1.0);
    hook(&mut app, &ctx, &mut raw);
    let output = ctx.run_ui(raw, |ui| {
        assert!(app.window_observation.capture(ui.ctx()).is_some());
    });
    assert_no_commands(&output);
    let output = ctx.run_ui(input(1.25, 1.0), |ui| {
        assert_eq!(app.window_observation.capture(ui.ctx()), None);
    });
    assert_no_commands(&output);
}
