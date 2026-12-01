use super::*;
use egui::epaint::Shape;

pub(super) type Ui = Harness<'static, Option<EditorApp>>;
pub(super) fn fresh() -> Ui {
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    h
}
pub(super) fn focus(h: &mut Ui, time: Time) {
    app(h).state.timeline.pixels_per_second = 120.0;
    app(h).state.timeline.scroll_seconds = (time.as_seconds() as f32 - 1.5).max(0.0);
    h.hover_at(egui::pos2(10.0, 10.0));
    h.run_idle();
}
fn is_row(label: &str) -> bool {
    ["marker-scope-clip", "marker-scope-timeline"]
        .iter()
        .any(|key| label.contains(&format!(" · {} · ", tr(key))))
}
pub(super) fn row_count(h: &Ui) -> usize {
    h.query_all_by_role(Role::Button)
        .filter(|node| {
            node.accesskit_node()
                .label()
                .is_some_and(|label| is_row(&label))
        })
        .count()
}
pub(super) fn painted_row(h: &Ui, label: &str) -> Option<Rect> {
    let rect = h.query_by_role_and_label(Role::Button, label)?.rect();
    h.output()
        .shapes
        .iter()
        .any(|shape| {
            shape.clip_rect.contains_rect(rect.shrink(0.5)) && has_text(&shape.shape, label)
        })
        .then_some(rect)
}
fn has_text(shape: &Shape, expected: &str) -> bool {
    match shape {
        Shape::Text(text) => text.galley.job.text == expected,
        Shape::Vec(shapes) => shapes.iter().any(|shape| has_text(shape, expected)),
        _ => false,
    }
}
pub(super) fn any_painted_row(h: &Ui) -> bool {
    h.query_all_by_role(Role::Button).any(|node| {
        node.accesskit_node()
            .label()
            .is_some_and(|label| is_row(&label) && painted_row(h, &label).is_some())
    })
}
pub(super) fn wheel(h: &mut Ui, point: egui::Pos2, delta: f32) {
    h.hover_at(point);
    h.step();
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        phase: egui::TouchPhase::Move,
        delta: egui::vec2(0.0, delta),
        modifiers: Modifiers::NONE,
    });
    // Consume the actual wheel event, then leave the row before waiting for
    // idle. A delayed tooltip is not part of this scrolling assertion.
    h.step();
    h.remove_cursor();
    h.run_idle();
}
pub(super) struct Snapshot {
    project: Project,
    document: u64,
    epoch: u64,
    revision: u64,
    path: Vec<ClipId>,
    undo: Option<u64>,
    redo: Option<u64>,
    dirty: bool,
}
impl Snapshot {
    pub(super) fn take(h: &mut Ui) -> Self {
        let app = app(h);
        Self {
            project: app.root_project().clone(),
            document: app.doc.instance_id(),
            epoch: app.doc.editor.identity_epoch(),
            revision: app.doc.editor.revision(),
            path: app.doc.editor.path().to_vec(),
            undo: app.doc.editor.undo_id(),
            redo: app.doc.editor.redo_id(),
            dirty: app.doc.is_dirty(),
        }
    }
    pub(super) fn assert_same(&self, h: &mut Ui) {
        let app = app(h);
        assert_eq!(app.root_project(), &self.project);
        assert_eq!(app.doc.instance_id(), self.document);
        assert_eq!(app.doc.editor.identity_epoch(), self.epoch);
        assert_eq!(app.doc.editor.revision(), self.revision);
        assert_eq!(app.doc.editor.path(), self.path);
        assert_eq!(app.doc.editor.undo_id(), self.undo);
        assert_eq!(app.doc.editor.redo_id(), self.redo);
        assert_eq!(app.doc.is_dirty(), self.dirty);
    }
}
