use super::*;

pub(super) fn install(h: &mut Harness<'static, Option<EditorApp>>) -> ClipId {
    let mut project = Project::default();
    let id = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(8.0),
                ClipSource::Color([35, 130, 230, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let a = app(h);
    a.doc = ct_app::document::Document::new(project, None);
    a.state.selection = vec![id];
    a.state.focused_track = 1;
    a.state.playhead = Time::from_seconds(6.0) + Time(1);
    h.run_idle();
    id
}

pub(super) fn configure(
    h: &mut Harness<'static, Option<EditorApp>>,
    range: (Time, Time),
    zoom: f32,
    scroll: f32,
) {
    let a = app(h);
    a.state.timeline.range = Some(range);
    a.state.timeline.snapping = false;
    a.state.timeline.pixels_per_second = zoom;
    a.state.timeline.scroll_seconds = scroll;
    h.run_idle();
}

pub(super) fn grip(h: &Harness<'static, Option<EditorApp>>, start: bool) -> egui::Rect {
    let key = if start {
        "timeline-range-start"
    } else {
        "timeline-range-end"
    };
    let label = ct_i18n::tr(key);
    h.query_by_role_and_label(Role::Button, &label)
        .unwrap_or_else(|| panic!("missing independently accessible range handle: {key}"))
        .rect()
}

pub(super) fn press_at(h: &mut Harness<'static, Option<EditorApp>>, pos: egui::Pos2) {
    h.hover_at(pos);
    h.step();
    h.drag_at(pos);
    h.step();
}

pub(super) fn release_at(h: &mut Harness<'static, Option<EditorApp>>, pos: egui::Pos2) {
    h.event(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    h.step();
    h.remove_cursor();
    h.run_idle();
}

pub(super) fn move_edge(h: &mut Harness<'static, Option<EditorApp>>, start: bool, delta: f32) {
    let rect = grip(h, start);
    let from = rect.center() + egui::vec2(rect.width() * 0.2, 0.0);
    press_at(h, from);
    for step in 1..=4 {
        h.hover_at(from + egui::vec2(delta * step as f32 / 4.0, 0.0));
        h.step();
    }
    release_at(h, from + egui::vec2(delta, 0.0));
}

pub(super) struct Snapshot {
    json: String,
    revision: u64,
    undo: Option<u64>,
    dirty: bool,
    selection: Vec<ClipId>,
    focus: usize,
    playhead: Time,
}

impl Snapshot {
    pub(super) fn take(h: &mut Harness<'static, Option<EditorApp>>) -> Self {
        let a = app(h);
        Self {
            json: a.root_project().to_json(None).unwrap(),
            revision: a.doc.editor.revision(),
            undo: a.doc.editor.undo_id(),
            dirty: a.doc.is_dirty(),
            selection: a.state.selection.clone(),
            focus: a.state.focused_track,
            playhead: a.state.playhead,
        }
    }

    pub(super) fn assert_unchanged(&self, h: &mut Harness<'static, Option<EditorApp>>) {
        let a = app(h);
        assert_eq!(a.root_project().to_json(None).unwrap(), self.json);
        assert_eq!(a.doc.editor.revision(), self.revision);
        assert_eq!(a.doc.editor.undo_id(), self.undo);
        assert_eq!(a.doc.is_dirty(), self.dirty);
        assert_eq!(a.state.selection, self.selection);
        assert_eq!(a.state.focused_track, self.focus);
        assert_eq!(a.state.playhead, self.playhead);
        assert!(
            !a.is_dragging_edit(),
            "range adjustment cannot open a model gesture"
        );
    }
}
