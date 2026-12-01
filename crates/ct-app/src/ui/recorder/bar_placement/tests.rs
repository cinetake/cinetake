//! Actual viewport commands with generated monitor geometry; no HWND/device query.

use super::*;
use std::cell::Cell;

mod origins;
mod scale;

fn display(origin: [i32; 2], size: [u32; 2]) -> Monitor {
    Monitor {
        id: "generated-display".into(),
        origin,
        size,
    }
}

fn commands(
    geometry: Option<Monitor>,
    handle: Option<usize>,
    native_scale: f32,
    zoom: f32,
) -> (Vec<ViewportCommand>, usize) {
    let ctx = Context::default();
    ctx.set_zoom_factor(zoom);
    let mut input = egui::RawInput::default();
    let viewport = input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
    viewport.native_pixels_per_point = Some(native_scale);
    // A valid size alone must not invent a desktop origin when querying fails.
    let size = geometry
        .as_ref()
        .map_or([1920, 1080], |monitor| monitor.size);
    viewport.monitor_size =
        Some(egui::vec2(size[0] as f32, size[1] as f32) / (native_scale * zoom));
    // Consume egui's initial SetTheme(SystemDefault) before exercising placement.
    // The measured frame still checks every emitted command without filtering.
    let mut initial = ctx.run_ui(input.clone(), |_| {});
    initial.textures_delta.clear();
    let queries = Cell::new(0);
    let mut geometry = geometry;
    let mut output = ctx.run_ui(input, |ui| {
        assert_eq!(ui.ctx().pixels_per_point(), native_scale * zoom);
        place(ui.ctx(), handle, |selected| {
            assert_eq!(selected, 123, "query the exact editor handle");
            queries.set(queries.get() + 1);
            geometry.take()
        });
    });
    output.textures_delta.clear();
    (
        output
            .viewport_output
            .remove(&egui::ViewportId::ROOT)
            .unwrap()
            .commands,
        queries.get(),
    )
}

fn position(origin: [i32; 2], size: [u32; 2], native: f32, zoom: f32) -> egui::Pos2 {
    let (commands, _) = commands(Some(display(origin, size)), Some(123), native, zoom);
    assert_eq!(
        commands.len(),
        1,
        "placement must not resize or change window state: {commands:?}"
    );
    match commands[0] {
        ViewportCommand::OuterPosition(position) => position,
        ref other => panic!("expected the actual position command, received {other:?}"),
    }
}

#[test]
fn missing_editor_handle_keeps_its_current_position_without_querying() {
    let (commands, queries) = commands(Some(display([-1920, 0], [1920, 1080])), None, 1.0, 1.0);
    assert!(
        commands.is_empty(),
        "a monitor size alone cannot locate the window"
    );
    assert_eq!(queries, 0);
}

#[test]
fn failed_monitor_query_keeps_current_position_and_queries_exactly_once() {
    let (commands, queries) = commands(None, Some(123), 1.0, 1.0);
    assert!(
        commands.is_empty(),
        "do not guess primary origin on a failed query"
    );
    assert_eq!(queries, 1);
}

#[test]
fn successful_geometry_comes_from_one_exact_editor_handle_query() {
    let (_, queries) = commands(Some(display([0, 0], [1920, 1080])), Some(123), 1.0, 1.0);
    assert_eq!(
        queries, 1,
        "monitor identity, origin and size must share one snapshot"
    );
}
