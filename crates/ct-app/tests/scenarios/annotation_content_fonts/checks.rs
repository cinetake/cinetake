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
        "HOST FONT PREREQUISITE: existing ensure_cjk cannot supply {missing:?}; not a product RED"
    );
}

pub(super) fn glyphs(h: &Harness<'static, Option<EditorApp>>, surface: &str) {
    assert_eq!(ct_i18n::language(), Language::English);
    let missing = missing(&h.ctx);
    assert!(
        missing.is_empty(),
        "{surface} must request installed glyphs in a fresh English editor without menu side effects: {missing:?}"
    );
}

fn missing(ctx: &Context) -> Vec<char> {
    ctx.fonts_mut(|fonts| {
        let font = FontId::proportional(14.0);
        "日本語"
            .chars()
            .filter(|ch| !fonts.has_glyph(&font, *ch))
            .collect()
    })
}

pub(super) fn painted(h: &Harness<'static, Option<EditorApp>>, expected: &str, area: Rect) -> bool {
    h.output().shapes.iter().any(|shape| {
        bounds(&shape.shape, expected).is_some_and(|bounds| {
            shape
                .clip_rect
                .intersect(bounds)
                .intersect(area)
                .is_positive()
        })
    })
}

fn bounds(shape: &Shape, expected: &str) -> Option<Rect> {
    match shape {
        Shape::Text(text) if text.galley.job.text == expected => Some(shape.visual_bounding_rect()),
        Shape::Vec(shapes) => shapes.iter().find_map(|shape| bounds(shape, expected)),
        _ => None,
    }
}

pub(super) struct Snapshot {
    project: ct_model::Project,
    document: u64,
    revision: u64,
    epoch: u64,
    undo: Option<u64>,
    redo: Option<u64>,
    dirty: bool,
    selection: Vec<ct_model::ClipId>,
    playhead: Time,
}

impl Snapshot {
    pub(super) fn of(app: &EditorApp) -> Self {
        Self {
            project: app.root_project().clone(),
            document: app.doc.instance_id(),
            revision: app.doc.editor.revision(),
            epoch: app.doc.editor.identity_epoch(),
            undo: app.doc.editor.undo_id(),
            redo: app.doc.editor.redo_id(),
            dirty: app.doc.is_dirty(),
            selection: app.state.selection.clone(),
            playhead: app.state.playhead,
        }
    }

    pub(super) fn check(&self, app: &EditorApp) {
        assert!(app.root_project() == &self.project);
        assert_eq!(app.doc.instance_id(), self.document);
        assert_eq!(app.doc.editor.revision(), self.revision);
        assert_eq!(app.doc.editor.identity_epoch(), self.epoch);
        assert_eq!(app.doc.editor.undo_id(), self.undo);
        assert_eq!(app.doc.editor.redo_id(), self.redo);
        assert_eq!(app.doc.is_dirty(), self.dirty);
        assert_eq!(app.state.selection, self.selection);
        assert_eq!(app.state.playhead, self.playhead);
        assert_eq!(app.settings.effective_language(), Language::English);
    }
}
