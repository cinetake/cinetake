use super::*;

#[test]
fn actual_range_buttons_preserve_history_restore_context_and_forget_on_apply_undo() {
    if crate::isolated_ui_test::run() {
        return;
    }
    use egui::accesskit::Role;
    use egui_kittest::{Harness, kittest::Queryable};
    let fixture = Fixture::new();
    let previous = Some((ms(100), ms(200)));
    let mut h = Harness::builder()
        .with_size(egui::vec2(1100.0, 1000.0))
        .build_ui_state(
            |ui, app: &mut Option<EditorApp>| {
                let app = app.get_or_insert_with(|| {
                    let mut app = fixture.app(ui.ctx());
                    app.state.timeline.range = previous;
                    reviewed(&mut app);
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
    let click = |h: &mut Harness<'_, Option<EditorApp>>, key: &str| {
        h.get_by_role_and_label(Role::Button, &ct_i18n::tr(key))
            .scroll_to_me();
        h.run_steps(20);
        h.get_by_role_and_label(Role::Button, &ct_i18n::tr(key))
            .click();
        h.run_steps(2);
    };
    click(&mut h, "transcript-cut-preview-range");
    let app = h.state().as_ref().unwrap();
    assert_eq!(app.state.timeline.range, Some((ms(3500), ms(4500))));
    assert!(panel_view(app).unwrap().can_apply);
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), history);
    assert_eq!(app.state.playhead, playhead);
    click(&mut h, "transcript-cut-clear-range");
    assert_eq!(h.state().as_ref().unwrap().state.timeline.range, previous);
    click(&mut h, "transcript-cut-preview-range");
    click(&mut h, "transcript-cut-apply");
    let ctx = h.ctx.clone();
    let app = h.state_mut().as_mut().unwrap();
    assert_eq!(app.state.timeline.range, None);
    assert!(!can_clear_preview(app));
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before);
    super::super::super::update(app, &ctx);
    assert_eq!(
        app.state.timeline.range, None,
        "Undo cannot restore runtime preview custody"
    );
    assert_eq!(std::fs::read(&fixture.path).unwrap(), fixture.original);
}

#[test]
fn noops_bound_changes_foreign_ranges_and_replaced_owners_keep_their_custody() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = Context::default();
    let fixture = Fixture::new();
    let mut app = fixture.app(&ctx);
    let before = app.root_project().clone();
    let history = app.doc.editor.undo_id();
    let previous = Some((ms(100), ms(200)));
    app.state.timeline.range = previous;
    reviewed(&mut app);
    assert!(preview(&mut app));
    assert!(!preview(&mut app));
    assert!(!set_boundary(&mut app, Boundary::Start, ms(3500)));
    assert!(panel_view(&app).unwrap().can_apply);
    assert_eq!(app.state.timeline.range, Some((ms(3500), ms(4500))));
    assert!(set_boundary(&mut app, Boundary::Start, ms(3400)));
    assert_eq!(app.state.timeline.range, previous);
    assert!(!can_clear_preview(&app));
    assert!(!panel_view(&app).unwrap().confirmed);
    assert!(preview(&mut app));
    let user_range = Some((ms(700), ms(900)));
    app.state.timeline.range = user_range;
    close(&mut app);
    assert_eq!(app.state.timeline.range, user_range);
    fixture.authorize(&mut app);
    reviewed(&mut app);
    assert!(preview(&mut app));
    let displayed = app.state.timeline.range;
    app.doc.editor = app.doc.editor.clone();
    super::super::super::update(&mut app, &ctx);
    assert_eq!(
        app.state.timeline.range, displayed,
        "equal-numbered replacement owns its current range"
    );
    assert!(!can_clear_preview(&app));
    assert!(panel_view(&app).is_none());
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), history);
}

#[test]
fn segment_and_manual_previews_handoff_without_nested_restorations() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = Context::default();
    let fixture = Fixture::new();
    let mut app = fixture.app(&ctx);
    let previous = Some((ms(100), ms(200)));
    app.state.timeline.range = previous;
    let before = app.root_project().clone();
    let history = app.doc.editor.undo_id();
    reviewed(&mut app);
    assert!(preview(&mut app));
    assert!(span_review::mark_start(&mut app));
    assert!(span_review::mark_end(&mut app));
    assert!(span_review::preview(&mut app));
    assert!(!can_clear_preview(&app));
    assert_eq!(app.state.timeline.range, Some((ms(3500), ms(4000))));
    assert!(preview(&mut app));
    assert!(!span_review::can_clear_preview(&app));
    close(&mut app);
    assert_eq!(app.state.timeline.range, previous);
    span_review::clear_preview(&mut app);
    assert_eq!(app.state.timeline.range, previous);
    fixture.authorize(&mut app);
    reviewed(&mut app);
    assert!(preview(&mut app));
    super::super::super::close(&mut app);
    super::super::super::update(&mut app, &ctx);
    assert_eq!(app.state.timeline.range, previous);
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), history);
}
