use super::*;

#[test]
fn actual_frame_buttons_keep_subframe_ticks_and_require_fresh_apply_confirmation() {
    if crate::isolated_ui_test::run() {
        return;
    }
    use egui::accesskit::Role;
    use egui_kittest::{Harness, kittest::Queryable};
    let fixture = Fixture::new();
    let previous = Some((ms(100), ms(200)));
    let initial = Time(ms(3500).ticks() + 7);
    let mut h = Harness::builder()
        .with_size(egui::vec2(1100.0, 1000.0))
        .build_ui_state(
            |ui, app: &mut Option<EditorApp>| {
                let app = app.get_or_insert_with(|| {
                    let mut app = fixture.app(ui.ctx());
                    app.doc
                        .editor
                        .apply_root_edit("Generated NTSC project", |p| {
                            p.settings.frame_rate = ct_model::FrameRate::FPS_29_97;
                            Ok(())
                        })
                        .unwrap();
                    fixture.authorize(&mut app);
                    reviewed(&mut app);
                    assert!(set_boundary(&mut app, Boundary::Start, initial));
                    assert!(confirm(&mut app, true));
                    app.state.timeline.range = previous;
                    assert!(preview(&mut app));
                    app
                });
                super::super::super::update(app, ui.ctx());
                show_window(app, ui.ctx());
            },
            None,
        );
    h.run_steps(3);
    let before = h.state().as_ref().unwrap().root_project().clone();
    let history = h.state().as_ref().unwrap().doc.editor.undo_id();
    let playhead = h.state().as_ref().unwrap().state.playhead;
    let delta = ct_model::FrameRate::FPS_29_97.frame_duration();
    for (boundary, key, expected_start, expected_end) in [
        (
            "transcript-cut-start",
            "action-next-frame",
            initial + delta,
            ms(4500),
        ),
        (
            "transcript-cut-start",
            "action-prev-frame",
            initial,
            ms(4500),
        ),
        (
            "transcript-cut-end",
            "action-prev-frame",
            initial,
            ms(4500) - delta,
        ),
        ("transcript-cut-end", "action-next-frame", initial, ms(4500)),
    ] {
        let name = format!("{}: {}", ct_i18n::tr(boundary), ct_i18n::tr(key));
        h.get_by_role_and_label(Role::Button, &name).scroll_to_me();
        h.run_steps(20);
        h.get_by_role_and_label(Role::Button, &name).click();
        h.run_steps(2);
        let app = h.state().as_ref().unwrap();
        let view = panel_view(app).unwrap();
        assert_eq!(
            (view.start, view.end),
            (Some(expected_start), Some(expected_end))
        );
        assert!(!view.confirmed && !view.can_apply);
        assert_eq!(app.state.timeline.range, previous);
        assert_eq!(app.state.playhead, playhead);
        assert_eq!(app.root_project(), &before);
        assert_eq!(app.doc.editor.undo_id(), history);
    }
    let ctx = h.ctx.clone();
    let app = h.state_mut().as_mut().unwrap();
    assert!(confirm(app, true));
    assert!(apply(app, &ctx));
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), history);
    assert_eq!(std::fs::read(&fixture.path).unwrap(), fixture.original);
}

#[test]
fn frame_steps_refuse_unset_negative_overflow_and_stale_owners_without_side_effects() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let ctx = Context::default();
    let mut app = fixture.app(&ctx);
    assert!(open(&mut app));
    assert!(!frame_step::step(&mut app, Boundary::Start, true));
    assert!(set_boundary(&mut app, Boundary::Start, Time::ZERO));
    assert!(!frame_step::step(&mut app, Boundary::Start, false));
    assert_eq!(state(&app).start, Some(Time::ZERO));
    assert!(set_boundary(&mut app, Boundary::Start, Time::MAX));
    assert!(!frame_step::step(&mut app, Boundary::Start, true));
    assert_eq!(state(&app).start, Some(Time::MAX));
    assert!(set_boundary(&mut app, Boundary::Start, ms(3500)));
    assert!(set_boundary(&mut app, Boundary::End, ms(4500)));
    assert!(confirm(&mut app, true));
    let before = app.root_project().clone();
    let history = app.doc.editor.undo_id();
    app.doc.editor = app.doc.editor.clone();
    assert!(!frame_step::step(&mut app, Boundary::Start, true));
    assert_eq!(state(&app).start, Some(ms(3500)));
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), history);
    assert_eq!(std::fs::read(&fixture.path).unwrap(), fixture.original);
}
