use super::*;

pub fn flow() {
    use ct_app::ui::{clip_links, groups};
    use ct_model::{Clip, ClipSource, Time};
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    let ids = app(&mut h)
        .edit("Link fixture", |p| {
            let mut ids = Vec::new();
            for (track, start, color) in
                [(0, 0.0, [200, 50, 20, 255]), (1, 1.0, [20, 50, 200, 255])]
            {
                ids.push(p.timeline.insert_clip(
                    track,
                    Clip::new(
                        Time::from_seconds(start),
                        Time::from_seconds(4.0),
                        ClipSource::Color(color),
                        Time::ZERO,
                        None,
                    ),
                )?);
            }
            Ok(ids)
        })
        .unwrap();
    let group = app(&mut h)
        .edit("Group fixture", |p| p.timeline.group_clips(&ids))
        .unwrap();
    groups::open(app(&mut h), group);
    h.run_idle();
    let ids = app(&mut h).project().timeline.all_clip_ids();
    app(&mut h).state.selection = ids.clone();
    let before = app(&mut h).root_project().clone();
    app(&mut h).state.run(Action::LinkSelection);
    h.run_idle();
    let linked = app(&mut h).root_project().clone();
    assert_ne!(linked, before);
    let link = app(&mut h)
        .project()
        .timeline
        .clip(ids[0])
        .unwrap()
        .edit_link
        .unwrap();
    assert!(
        ids.iter()
            .all(|id| app(&mut h).project().timeline.clip(*id).unwrap().edit_link == Some(link))
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).root_project(),
        &before,
        "link is one nested global undo"
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    clip_links::select(app(&mut h), ids[0], false);
    assert_eq!(app(&mut h).state.selection.len(), 2);
    clip_links::select(app(&mut h), ids[1], true);
    assert!(
        app(&mut h).state.selection.is_empty(),
        "toggle removes the whole link"
    );
    clip_links::select(app(&mut h), ids[0], false);
    h.run_idle();
    let (from, to) = {
        let a = app(&mut h);
        let at = a.project().timeline.find(ids[0]).unwrap();
        let tracks = a.project().timeline.tracks.len();
        let from = a
            .state
            .timeline
            .screen_pos(Time::from_seconds(2.0), at.track, tracks);
        (
            from,
            from + egui::vec2(a.state.timeline.pixels_per_second * 2.0, 0.0),
        )
    };
    drag_between(&mut h, from, to);
    h.run_idle();
    let moved = app(&mut h).root_project().clone();
    assert_ne!(moved, linked);
    let timeline = &app(&mut h).project().timeline;
    assert_eq!(
        timeline.clip(ids[1]).unwrap().start - timeline.clip(ids[0]).unwrap().start,
        Time::from_seconds(1.0)
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).root_project(),
        &linked,
        "linked drag is one undo"
    );
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        h.key_press_modifiers(Modifiers::COMMAND, Key::K);
        h.run_idle();
        app(&mut h).state.palette.as_mut().unwrap().query = Action::UnlinkSelection.label();
        h.run_idle();
        screenshot(&mut h, &format!("phase10d-clip-links-{suffix}"));
        h.key_press(Key::Escape);
        h.run_idle();
    }
    app(&mut h).state.run(Action::UnlinkSelection);
    h.run_idle();
    assert!(ids.iter().all(|id| {
        app(&mut h)
            .project()
            .timeline
            .clip(*id)
            .unwrap()
            .edit_link
            .is_none()
    }));
    clip_links::select(app(&mut h), ids[0], false);
    assert_eq!(app(&mut h).state.selection, vec![ids[0]]);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &linked);
}
