use super::*;

pub(super) fn flow() {
    let (project, ids) = fixture();
    let mut h = install(project);
    indications(&mut h, &ids, &[1, 2]);
    let original = app(&mut h).root_project().clone();
    app(&mut h).state.run(Action::UnlinkSelection);
    h.run_idle();
    let unlinked = app(&mut h).root_project().clone();
    assert_ne!(unlinked, original);
    indications(&mut h, &ids, &[]);
    description(&h, "Companion A", false, None);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &original);
    indications(&mut h, &ids, &[1, 2]);
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &unlinked);
    indications(&mut h, &ids, &[]);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    indications(&mut h, &ids, &[1, 2]);
    let from = clip_rect(&mut h, 0).center();
    drag_between(&mut h, from, from + egui::vec2(60.0, 0.0));
    h.run_idle();
    assert_eq!(app(&mut h).state.selection, [ids[0]]);
    for (index, id) in ids.iter().enumerate() {
        let expected = if index == 3 { 1.0 } else { 1.5 };
        assert_eq!(
            app(&mut h).project().timeline.clip(*id).unwrap().start,
            Time::from_seconds(expected)
        );
    }
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).root_project(),
        &original,
        "one coupled drag is one Undo"
    );
    // A relationship view of two selected clips is not the exact target set of
    // an edge gesture: only the grabbed clip's recording closure trims.
    app(&mut h).state.selection = vec![ids[0], ids[3]];
    h.run_idle();
    let rect = clip_rect(&mut h, 0);
    drag_between(
        &mut h,
        egui::pos2(rect.right() - 2.0, rect.center().y),
        egui::pos2(rect.right() - 60.0, rect.center().y),
    );
    h.run_idle();
    for (index, id) in ids.iter().enumerate() {
        let clip = app(&mut h).project().timeline.clip(*id).unwrap();
        assert_eq!(clip.start, Time::from_seconds(1.0));
        assert_eq!(
            clip.duration,
            Time::from_seconds(if index == 3 { 3.0 } else { 2.5 })
        );
    }
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).root_project(),
        &original,
        "plain trim is one Undo"
    );
    app(&mut h).state.selection = vec![ids[0], ids[3]];
    app(&mut h).state.run(Action::LinkSelection);
    h.run_idle();
    let linked = app(&mut h).root_project().clone();
    assert_ne!(linked, original);
    assert_eq!(
        app(&mut h).project().timeline.edit_group_ids(&[ids[0]]),
        ids
    );
    description(&h, "Anchor", true, Some("timeline-linked-clip"));
    description(&h, "Independent copy", true, Some("timeline-linked-clip"));
    description(&h, "Companion A", false, Some("timeline-linked-partner"));
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &original);
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &linked);
}
