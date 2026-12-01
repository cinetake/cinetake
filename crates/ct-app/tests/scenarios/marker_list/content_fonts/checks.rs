use super::*;
use egui::{Context, FontId, epaint::Shape};

pub(super) fn host_fonts() {
    let ctx = Context::default();
    let mut fonts = ct_app::fonts::FontState::install(&ctx, Language::English);
    fonts.ensure_cjk(&ctx, Language::English);
    ctx.run_ui(Default::default(), |_| {})
        .drop_without_applying_deltas();
    let missing = missing(&ctx);
    assert!(
        missing.is_empty(),
        "HOST FONT PREREQUISITE: existing fallback cannot supply {missing:?}; not a marker-content RED"
    );
}

pub(super) fn missing(ctx: &Context) -> Vec<char> {
    ctx.fonts_mut(|fonts| {
        let font = FontId::proportional(14.0);
        CJK.chars()
            .filter(|ch| !fonts.has_glyph(&font, *ch))
            .collect()
    })
}

pub(super) fn assert_unloaded(h: &Ui, context: &str) {
    assert!(
        !missing(&h.ctx).is_empty(),
        "{context}: a fresh non-CJK UI must not be primed by another content surface or menu; this is a fixture isolation prerequisite"
    );
}

pub(super) fn glyphs(h: &Ui, surface: &str) {
    assert_eq!(ct_i18n::language(), Language::English);
    let missing = missing(&h.ctx);
    assert!(
        missing.is_empty(),
        "{surface} must request installed CJK glyphs in a fresh English UI: {missing:?}"
    );
}

pub(super) fn settle(h: &mut Ui) {
    h.run_idle();
    h.step();
    h.run_idle();
}

pub(super) fn rename(h: &mut Ui, address: &MarkerAddress, time: Time, text: &str) {
    app(h)
        .edit("Generated marker content", |project| {
            let timeline = project.timeline.at_path_mut(&address.path).unwrap();
            if let Some(clip) = address.clip {
                timeline.set_clip_marker(clip, address.id, time, text)
            } else {
                timeline.rename_marker(address.id, text)
            }
        })
        .unwrap();
}

pub(super) fn painted_text(h: &Ui, text: &str, area: Rect) -> bool {
    fn bounds(shape: &Shape, text: &str) -> Option<Rect> {
        match shape {
            Shape::Text(text_shape) if text_shape.galley.job.text == text => {
                Some(shape.visual_bounding_rect())
            }
            Shape::Vec(shapes) => shapes.iter().find_map(|shape| bounds(shape, text)),
            _ => None,
        }
    }
    h.output().shapes.iter().any(|shape| {
        bounds(&shape.shape, text).is_some_and(|bounds| {
            shape
                .clip_rect
                .intersect(bounds)
                .intersect(area)
                .is_positive()
        })
    })
}
