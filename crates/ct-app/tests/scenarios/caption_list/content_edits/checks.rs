use super::*;
use egui::{Context, FontId, epaint::Shape};

pub(super) fn host_fonts() {
    let ctx = Context::default();
    let mut fonts = ct_app::fonts::FontState::install(&ctx, Language::English);
    fonts.ensure_cjk(&ctx, Language::English);
    ctx.run_ui(Default::default(), |_| {})
        .drop_without_applying_deltas();
    let missing = missing(&ctx, &format!("{TYPED}{PASTED}"));
    assert!(
        missing.is_empty(),
        "HOST FONT PREREQUISITE: existing installed fallbacks cannot supply {missing:?}; \
         this is an environment limit, not a content-loading RED"
    );
}

pub(super) fn edited(
    h: &mut Harness<'static, Option<EditorApp>>,
    before: &Project,
    original: &Caption,
    text: &str,
    language: Language,
) -> Project {
    let mut expected = before.clone();
    expected
        .timeline
        .captions
        .cue_mut(original.id)
        .unwrap()
        .text = text.into();
    assert!(
        app(h).root_project() == &expected,
        "only the selected cue text changes; timing, fade, import metadata and neighbors remain exact"
    );
    assert_eq!(app(h).state.timeline.captions.selected, Some(original.id));
    assert_eq!(app(h).settings.effective_language(), language);
    assert_eq!(ct_i18n::language(), language);
    let name = tr("cap-text");
    assert_eq!(h.get_by_label(&name).value().as_deref(), Some(text));
    let area = h.get_by_label(&name).rect();
    assert!(area.is_positive() && h.ctx.viewport_rect().contains_rect(area));
    assert!(
        h.output()
            .shapes
            .iter()
            .any(|shape| { shape.clip_rect.intersects(area) && contains_text(&shape.shape, text) }),
        "the actual textarea paints the entered CJK text, not just an accessible value"
    );
    let missing = missing(&h.ctx, text);
    assert!(
        missing.is_empty(),
        "{} newly entered caption text needs installed glyphs without menu side effects: {missing:?}",
        language.code()
    );
    expected
}

pub(super) fn history(
    h: &mut Harness<'static, Option<EditorApp>>,
    action: Action,
    expected: &Project,
) {
    app(h).state.run(action);
    h.run_idle();
    assert!(
        app(h).root_project() == expected,
        "one gesture is one Undo/Redo step"
    );
}

fn missing(ctx: &Context, text: &str) -> Vec<char> {
    ctx.fonts_mut(|fonts| {
        let font = FontId::proportional(14.0);
        text.chars()
            .filter(|ch| !ch.is_whitespace() && !fonts.has_glyph(&font, *ch))
            .collect()
    })
}

fn contains_text(shape: &Shape, expected: &str) -> bool {
    match shape {
        Shape::Text(text) => text.galley.job.text == expected,
        Shape::Vec(shapes) => shapes.iter().any(|shape| contains_text(shape, expected)),
        _ => false,
    }
}
