use super::*;

pub(super) type TestHarness = Harness<'static, Option<EditorApp>>;

pub(super) fn t(seconds: f64) -> Time {
    Time::from_seconds(seconds)
}

pub(super) fn project() -> (Project, ClipId) {
    let mut project = Project::default();
    project.settings.canvas = [320, 180];
    let id = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                t(10.0),
                ClipSource::Color([35, 130, 200, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project.timeline.validate().unwrap();
    (project, id)
}

pub(super) fn harness_for(project: Project, selected: ClipId) -> TestHarness {
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    app(&mut h).doc = Document::new(project, None);
    app(&mut h).state.selection = vec![selected];
    configure(&mut h);
    h.run_idle();
    h
}

pub(super) fn configure(h: &mut TestHarness) {
    let editor = app(h);
    editor.state.timeline.range = Some((t(1.0), t(3.0)));
    editor.state.timeline.pixels_per_second = 100.0;
    editor.state.timeline.scroll_seconds = 0.0;
    editor.state.timeline.snapping = false;
    editor.state.playhead = t(0.5);
}

pub(super) fn model(h: &mut TestHarness) -> (Option<u64>, bool, String) {
    let editor = app(h);
    (
        editor.doc.editor.undo_id(),
        editor.doc.is_dirty(),
        editor.root_project().to_json(None).unwrap(),
    )
}

pub(super) fn hold_start(h: &mut TestHarness) -> egui::Pos2 {
    h.run_idle();
    let before = model(h);
    let revision = app(h).doc.editor.revision();
    let selection = app(h).state.selection.clone();
    let playhead = app(h).state.playhead;
    let range = app(h).state.timeline.range.unwrap();
    let from = h
        .get_by_role_and_label(Role::Button, "Range start")
        .rect()
        .center();
    h.hover_at(from);
    h.step();
    h.drag_at(from);
    h.step();
    let held = from + egui::vec2(24.0, 0.0);
    h.hover_at(held);
    h.step();
    assert!(h.ctx.input(|input| input.pointer.primary_down()));
    let actual = app(h).state.timeline.range.unwrap();
    assert!(
        actual.0 > range.0 && actual.0 < range.1,
        "the real grip must move before an owner is invalidated"
    );
    assert_eq!(actual.1, range.1);
    assert!(app(h).state.timeline.is_dragging());
    assert!(!app(h).is_dragging_edit(), "range refinement is view state");
    assert_eq!(model(h), before);
    assert_eq!(app(h).doc.editor.revision(), revision);
    assert_eq!(app(h).state.selection, selection);
    assert_eq!(app(h).state.playhead, playhead);
    held
}

pub(super) fn release(h: &mut TestHarness, at: egui::Pos2) {
    h.drop_at(at);
    h.step();
    h.run_idle();
    assert!(!h.ctx.input(|input| input.pointer.primary_down()));
    assert!(!app(h).state.timeline.is_dragging());
}
