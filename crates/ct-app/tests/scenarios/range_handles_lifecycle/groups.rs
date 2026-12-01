use super::*;

pub fn flow() {
    let (mut project, child) = project();
    let inner = std::mem::take(&mut project.timeline);
    project.timeline.add_track(0);
    let group = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                t(10.0),
                ClipSource::Group(Box::new(ct_model::Group::new(inner))),
                Time::ZERO,
                Some(t(10.0)),
            ),
        )
        .unwrap();
    let mut h = harness_for(project, group);
    let root_range = app(&mut h).state.timeline.range;
    let before = model(&mut h);
    ct_app::ui::groups::open(app(&mut h), group);
    assert_eq!(app(&mut h).doc.editor.path(), &[group]);
    app(&mut h).state.selection = vec![child];
    configure(&mut h);
    h.run_idle();
    let held = hold_start(&mut h);
    let child_range = app(&mut h).state.timeline.range;
    ct_app::ui::groups::navigate(app(&mut h), vec![]);
    assert!(app(&mut h).doc.editor.path().is_empty());
    assert_eq!(app(&mut h).state.timeline.range, root_range);
    h.hover_at(held + egui::vec2(30.0, 0.0));
    h.step();
    assert!(h.ctx.input(|input| input.pointer.primary_down()));
    assert_eq!(app(&mut h).state.timeline.range, root_range);
    assert!(!app(&mut h).state.timeline.is_dragging());
    // Return before releasing: saved LocalView must not resurrect the old drag.
    ct_app::ui::groups::open(app(&mut h), group);
    assert_eq!(app(&mut h).doc.editor.path(), &[group]);
    assert_eq!(app(&mut h).state.timeline.range, child_range);
    h.hover_at(held + egui::vec2(70.0, 0.0));
    h.step();
    assert!(h.ctx.input(|input| input.pointer.primary_down()));
    assert_eq!(app(&mut h).state.timeline.range, child_range);
    assert!(
        !app(&mut h).state.timeline.is_dragging(),
        "saved child drag was revived"
    );
    assert_eq!(app(&mut h).state.selection, vec![child]);
    assert_eq!(
        model(&mut h),
        before,
        "navigation changes view revision, not root model/history"
    );
    release(&mut h, held + egui::vec2(70.0, 0.0));
    assert_eq!(app(&mut h).state.timeline.range, child_range);
}
