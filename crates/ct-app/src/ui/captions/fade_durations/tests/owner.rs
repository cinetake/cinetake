//! Current-owner authority before syncing, applying or ending a typing gesture.
use super::*;

#[test]
fn equal_numbered_editor_replacement_refuses_before_sync_or_apply_and_fresh_apply_is_one_undo() {
    for sync_first in [false, true] {
        let (_, mut app, id) = setup();
        assert!(open(&mut app, id));
        assert!(set_edge(&mut app, Edge::Entry, ms(500)));
        let original = history(&app);
        let owner = app.doc.editor.owner();
        let document = app.doc.instance_id();
        let epoch = app.doc.editor.identity_epoch();
        let scope = app.doc.editor.path().to_vec();
        // A public clone retains the exact model and counters but owns a distinct
        // live editor. No update or document replacement is needed for refusal.
        app.doc.editor = app.doc.editor.clone();
        assert_ne!(app.doc.editor.owner(), owner);
        assert_eq!(app.doc.instance_id(), document);
        assert_eq!(app.doc.editor.identity_epoch(), epoch);
        assert_eq!(app.doc.editor.path(), scope);
        assert_eq!(history(&app), original);
        assert!(values(&app).is_none());
        if sync_first {
            sync(&mut app);
            assert!(app.state.caption_fade.is_none());
        }
        assert!(!apply(&mut app));
        assert_eq!(history(&app), original);
        assert!(app.state.caption_fade.is_none());

        assert!(open(&mut app, id));
        assert!(set_edge(&mut app, Edge::Entry, ms(350) + Time(7)));
        assert!(set_edge(&mut app, Edge::Exit, ms(125) + Time(11)));
        assert!(apply(&mut app));
        let mut expected = original.0.clone();
        expected.timeline.captions.cue_mut(id).unwrap().fade = Some(
            CaptionFade::with_durations(ms(2000), ms(350) + Time(7), ms(125) + Time(11)).unwrap(),
        );
        assert_eq!(app.root_project(), &expected, "only the fade changes");
        assert!(app.doc.editor.undo());
        assert_eq!(app.root_project(), &original.0);
        assert!(!app.doc.editor.can_undo());
        assert!(app.doc.editor.redo());
        assert_eq!(app.root_project(), &expected);
    }
}

#[test]
fn stale_owner_apply_does_not_finish_a_current_unchanged_typing_gesture() {
    let (_, mut app, id) = setup();
    let original = app.root_project().clone();
    assert!(open(&mut app, id));
    assert!(set_edge(&mut app, Edge::Entry, ms(500)));
    app.doc.editor = app.doc.editor.clone();
    // An unchanged gesture deliberately leaves all public counters equal. A stale
    // Apply must not end it even before the first typed character arrives.
    app.edit_project_live("Current typing", |_| Ok(()));
    assert!(app.has_open_live_edit());
    let before = history(&app);
    assert!(!apply(&mut app));
    assert!(app.has_open_live_edit());
    assert_eq!(history(&app), before);
    assert!(!app.doc.editor.can_undo());
    app.edit_project_live("Current typing", |project| {
        project
            .timeline
            .captions
            .cue_mut(id)
            .unwrap()
            .text
            .push('!');
        Ok(())
    });
    app.finish_live_edit();
    assert_eq!(app.doc.editor.undo_label(), Some("Current typing"));
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
    assert!(!app.doc.editor.can_undo());
}

#[test]
fn existing_pending_action_guard_refuses_open_and_apply_without_finishing_typing() {
    let (_, mut app, id) = setup();
    app.state.pending = Some(crate::app::Pending::Quit);
    let before = history(&app);
    assert!(!open(&mut app, id));
    assert_eq!(history(&app), before);
    app.state.pending = None;
    assert!(open(&mut app, id));
    assert!(set_edge(&mut app, Edge::Exit, ms(500)));
    app.edit_project_live("Pending guarded typing", |_| Ok(()));
    app.state.pending = Some(crate::app::Pending::Quit);
    let before = history(&app);
    assert!(!apply(&mut app));
    assert!(app.has_open_live_edit());
    assert_eq!(history(&app), before);
    assert!(app.state.caption_fade.is_none());
}
