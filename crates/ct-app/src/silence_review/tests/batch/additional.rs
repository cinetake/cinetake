use super::*;

#[test]
fn stale_batch_does_not_finish_a_newer_uncommitted_typing_gesture() {
    let fixture = fixture::BatchFixture::new();
    let (ctx, mut app) = setup(&fixture);
    analyzed(&mut app, &ctx);
    two_marks(&mut app);
    let source = app.state.selection[0];
    app.edit_clip_live("Newer typing", source, |clip| {
        clip.name = Some("Typed after reviewing".into());
    });
    assert!(
        !app.doc.editor.can_undo(),
        "the newer gesture is still open"
    );
    let before = super::super::history(&app);
    let included = marks(&app);
    let range = app.state.timeline.range;
    assert_eq!(
        apply_marked(&mut app),
        Err(BatchError::Cut(CutError::Stale))
    );
    assert_eq!(super::super::history(&app), before);
    assert!(
        !app.doc.editor.can_undo(),
        "stale Apply cannot finish newer typing"
    );
    assert_eq!(marks(&app), included);
    assert_eq!(app.state.timeline.range, range);
    assert_eq!(app.silence_review.phase(), Phase::Ready);
    app.finish_live_edit();
    assert_eq!(app.doc.editor.undo_label(), Some("Newer typing"));
}

#[test]
fn actual_batch_command_rejects_stale_settings_before_generic_review_update() {
    let fixture = fixture::BatchFixture::new();
    let (ctx, mut app) = setup(&fixture);
    analyzed(&mut app, &ctx);
    two_marks(&mut app);
    app.silence_review.settings.padding_ms += 1;
    let before = super::super::history(&app);
    let included = marks(&app);
    let ranges = app.silence_review.ranges().to_vec();
    let selection = app.state.timeline.range;
    let at = app.state.playhead;
    crate::silence_review::commands::Command::ApplyMarked.execute(&mut app, &ctx);
    assert_eq!(super::super::history(&app), before);
    assert_eq!(marks(&app), included);
    assert_eq!(app.silence_review.ranges(), ranges);
    assert_eq!(app.silence_review.phase(), Phase::Ready);
    assert_eq!(app.state.timeline.range, selection);
    assert_eq!(app.state.playhead, at);
    assert!(
        app.state
            .notice
            .as_ref()
            .is_some_and(|notice| notice.is_error)
    );
}
