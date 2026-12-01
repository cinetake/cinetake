use super::*;
use crate::settings::Settings;

pub(super) fn outer() -> Rect {
    Rect::from_min_max(pos2(-1550.0, 50.0), pos2(-270.0, 950.0))
}

pub(super) fn inner() -> Rect {
    Rect::from_min_max(pos2(-1540.0, 90.0), pos2(-280.0, 940.0))
}

pub(super) fn setup(zoom: f32) -> (Context, EditorApp) {
    let ctx = Context::default();
    let settings = Settings {
        language: Some(ct_i18n::Language::English),
        ..Default::default()
    };
    let app = EditorApp::new_with_audio(&ctx, settings, None, None, || None);
    ctx.set_zoom_factor(zoom);
    // Consume egui's one-time SetTheme output and apply the requested initial zoom.
    let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
    output.textures_delta.clear();
    (ctx, app)
}

pub(super) fn input(native: f32, zoom: f32) -> RawInput {
    let mut raw = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1024.0, 768.0))),
        ..Default::default()
    };
    let viewport = raw.viewports.get_mut(&ViewportId::ROOT).unwrap();
    viewport.native_pixels_per_point = Some(native);
    viewport.outer_rect = Some(outer() / (native * zoom));
    viewport.inner_rect = Some(inner() / (native * zoom));
    raw
}

pub(super) fn hook(app: &mut EditorApp, ctx: &Context, raw: &mut RawInput) {
    let before = format!("{raw:?}");
    <EditorApp as eframe::App>::raw_input_hook(app, ctx, raw);
    assert_eq!(
        format!("{raw:?}"),
        before,
        "the observer cannot modify input"
    );
}

pub(super) fn assert_bounds(snapshot: Snapshot, zoom: f32) {
    assert_eq!(snapshot.outer, outer());
    assert_eq!(snapshot.inner, inner());
    assert_eq!(snapshot.native_scale, 1.25);
    assert_eq!(snapshot.zoom, zoom);
}

pub(super) fn assert_no_commands(output: &egui::FullOutput) {
    for viewport in output.viewport_output.values() {
        assert!(viewport.commands.is_empty(), "{:?}", viewport.commands);
    }
}
