//! Generated backend inputs exercise the real root hook without monitor queries.
use super::*;

fn monitor_input(size: [u32; 2], native: f32, zoom: f32) -> RawInput {
    let mut raw = input(native, zoom);
    let viewport = raw.viewports.get_mut(&ViewportId::ROOT).unwrap();
    viewport.monitor_size = Some(vec2(size[0] as f32, size[1] as f32) / (native * zoom));
    // Monitor size must not depend on position APIs unavailable on Wayland.
    viewport.inner_rect = None;
    viewport.outer_rect = None;
    raw
}

#[test]
fn monitor_dimensions_preserve_physical_pixels_across_native_dpi_and_ui_zoom() {
    for size in [[3440, 1440], [2160, 3840], [7680, 4320]] {
        for native in [1.0, 1.25, 1.5, 2.0] {
            for zoom in [0.75, 1.0, 1.1, 1.5] {
                let (ctx, mut app) = setup(zoom);
                let mut raw = monitor_input(size, native, zoom);
                hook(&mut app, &ctx, &mut raw);
                let mut output = ctx.run_ui(raw, |ui| {
                    assert_eq!(app.window_observation.monitor_size(ui.ctx()), Some(size));
                    assert!(app.window_observation.capture(ui.ctx()).is_none());
                });
                output.textures_delta.clear();
                assert_no_commands(&output);
            }
        }
    }
}

#[test]
fn monitor_uses_backend_scale_when_pending_zoom_changes_during_the_pass() {
    for (before, after) in [(1.0, 1.25), (1.5, 0.75)] {
        let (ctx, mut app) = setup(before);
        let mut raw = monitor_input([3440, 1440], 1.5, before);
        ctx.set_zoom_factor(after);
        hook(&mut app, &ctx, &mut raw);
        let mut seen = 0;
        let mut output = ctx.run_ui(raw, |ui| {
            seen += 1;
            assert_eq!(
                app.window_observation.monitor_size(ui.ctx()),
                Some([3440, 1440])
            );
            if seen == 1 {
                assert_eq!(ui.ctx().zoom_factor(), after);
                ui.ctx()
                    .request_discard("same backend monitor observation on repeated UI pass");
            }
        });
        output.textures_delta.clear();
        assert_eq!(seen, 2);
        assert_no_commands(&output);
    }
}

#[test]
fn monitor_replaces_previous_display_and_never_reuses_missing_or_stale_input() {
    let (ctx, mut app) = setup(1.0);
    for (size, native) in [
        ([1920, 1080], 1.0),
        ([3440, 1440], 1.25),
        ([1440, 2560], 1.5),
    ] {
        let mut raw = monitor_input(size, native, 1.0);
        hook(&mut app, &ctx, &mut raw);
        let mut output = ctx.run_ui(raw, |ui| {
            assert_eq!(app.window_observation.monitor_size(ui.ctx()), Some(size));
        });
        output.textures_delta.clear();
    }
    let mut missing = input(1.0, 1.0);
    hook(&mut app, &ctx, &mut missing);
    let mut output = ctx.run_ui(missing, |ui| {
        assert_eq!(app.window_observation.monitor_size(ui.ctx()), None);
    });
    output.textures_delta.clear();
    let mut valid = monitor_input([3440, 1440], 1.0, 1.0);
    hook(&mut app, &ctx, &mut valid);
    let mut output = ctx.run_ui(valid.clone(), |ui| {
        assert!(app.window_observation.monitor_size(ui.ctx()).is_some());
    });
    output.textures_delta.clear();
    let mut output = ctx.run_ui(valid, |ui| {
        assert_eq!(
            app.window_observation.monitor_size(ui.ctx()),
            None,
            "no fresh root hook"
        );
    });
    output.textures_delta.clear();
}

#[test]
fn child_monitor_does_not_replace_the_current_editor_monitor() {
    let (ctx, mut app) = setup(1.0);
    let mut root = monitor_input([3440, 1440], 1.25, 1.0);
    hook(&mut app, &ctx, &mut root);
    let mut child = monitor_input([1920, 1080], 1.0, 1.0);
    child.viewport_id = ViewportId::from_hash_of("monitor-format-child");
    child
        .viewports
        .insert(child.viewport_id, Default::default());
    hook(&mut app, &ctx, &mut child);
    assert_eq!(
        app.window_observation.monitor_size(&ctx),
        Some([3440, 1440])
    );
    let mut output = ctx.run_ui(child, |ui| {
        assert_eq!(app.window_observation.monitor_size(ui.ctx()), None);
    });
    output.textures_delta.clear();
}

#[test]
fn invalid_monitor_values_and_unsigned_overflow_remain_unavailable() {
    for size in [
        vec2(0.0, 1080.0),
        vec2(-1.0, 1080.0),
        vec2(f32::NAN, 1.0),
        vec2(1.0, f32::INFINITY),
        vec2(f32::MAX, 1.0),
        vec2(0.1, 1.0),
    ] {
        assert_eq!(physical_monitor(size, 1.0), None);
    }
    for scale in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::MAX] {
        assert_eq!(physical_monitor(vec2(3440.0, 1440.0), scale), None);
    }
    assert_eq!(
        physical_monitor(vec2(3440.01, 1439.99), 1.0),
        Some([3440, 1440])
    );
    let (ctx, mut app) = setup(1.0);
    for native in [
        None,
        Some(0.0),
        Some(-1.0),
        Some(f32::NAN),
        Some(f32::INFINITY),
    ] {
        let mut raw = monitor_input([3440, 1440], 1.0, 1.0);
        raw.viewports
            .get_mut(&ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = native;
        hook(&mut app, &ctx, &mut raw);
        assert_eq!(app.window_observation.monitor_size(&ctx), None);
    }
}
