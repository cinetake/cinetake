use super::*;
use egui::{Context, FontId, epaint::Shape};

pub(super) fn host() {
    let ctx = Context::default();
    let mut fonts = ct_app::fonts::FontState::install(&ctx, Language::English);
    fonts.ensure_cjk(&ctx, Language::English);
    ctx.run_ui(Default::default(), |_| {})
        .drop_without_applying_deltas();
    assert!(
        covered(&ctx),
        "HOST FONT PREREQUISITE: existing ensure_cjk must supply 日本語; no product RED otherwise"
    );
}

fn covered(ctx: &Context) -> bool {
    ctx.fonts_mut(|fonts| {
        let font = FontId::proportional(14.0);
        "日本語".chars().all(|ch| fonts.has_glyph(&font, ch))
    })
}

pub(super) fn glyphs(h: &Harness<'static, Option<EditorApp>>, expected: bool, reason: &str) {
    assert_eq!(covered(&h.ctx), expected, "{reason}");
}

pub(super) fn clip_of(h: &Harness<'static, Option<EditorApp>>, label: &str) -> Rect {
    h.output()
        .shapes
        .iter()
        .find(|shape| text(&shape.shape, label))
        .expect("an actual text shape supplies the measured viewport clip")
        .clip_rect
}

fn text(shape: &Shape, expected: &str) -> bool {
    match shape {
        Shape::Text(text) => text.galley.job.text == expected,
        Shape::Vec(shapes) => shapes.iter().any(|shape| text(shape, expected)),
        _ => false,
    }
}

pub(super) fn wheel(h: &mut Harness<'static, Option<EditorApp>>, point: egui::Pos2, delta: f32) {
    h.hover_at(point);
    h.step();
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        phase: egui::TouchPhase::Move,
        delta: egui::vec2(0.0, delta),
        modifiers: Modifiers::NONE,
    });
    h.run_idle();
}
