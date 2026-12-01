//! Generated stored-source drafts; no decoder, inference, device or persistent draft.
use super::*;
use crate::{app::Pending, transcription_review::transcripts::document_leave as leave};

fn history(app: &EditorApp) -> (ct_model::Project, u64, Option<u64>, Option<u64>, bool) {
    (
        app.root_project().clone(),
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    )
}
fn dirty_model(app: &mut EditorApp) {
    assert_eq!(
        app.edit_root("Generated retained model change", |project| {
            project.timeline.add_marker(Time(7), "Retained marker");
            Ok(())
        }),
        Some(())
    );
    assert!(app.doc.is_dirty());
}

#[test]
fn document_leave_exact_owned_draft_keep_stale_hidden_and_same_stage_replay_preserve_authority() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let ctx = Context::default();
    let mut app = fixture.app(&ctx);
    assert!(!has_uncommitted_correction(&app));
    assert!(!intercept_request(&mut app, &Pending::NewProject));
    assert!(verify(&mut app, &ctx));
    finish(&mut app, &ctx);
    let pin = app
        .transcription_review
        .transcripts
        .verified
        .as_ref()
        .map(|(_, pin)| Arc::as_ptr(pin));
    app.transcription_review.transcripts.text = String::new(); // Empty is real unapplied work.
    assert!(has_uncommitted_correction(&app));
    let since = app.doc.editor.undo_id();
    app.reopen_live_edit(since, "Retain human typing");
    let original = history(&app);
    let owner = app.doc.editor.owner();
    assert!(intercept_request(
        &mut app,
        &Pending::FromTemplate(Box::default())
    ));
    let first = leave::pending(&app).unwrap();
    assert!(intercept_perform(&mut app, &Pending::Quit));
    assert!(Arc::ptr_eq(&first, &leave::pending(&app).unwrap()));
    assert_eq!(history(&app), original);
    assert_eq!(app.doc.editor.owner(), owner);
    assert_eq!(
        app.transcription_review
            .transcripts
            .verified
            .as_ref()
            .map(|(_, pin)| Arc::as_ptr(pin)),
        pin
    );
    assert!(app.has_open_live_edit());
    assert!(leave::keep(&mut app, &first));
    assert!(!transition_pending(&app));
    assert_eq!(app.transcription_review.transcripts.text, "");
    assert_eq!(history(&app), original);
    assert!(app.has_open_live_edit());
    assert_eq!(
        app.transcription_review
            .transcripts
            .verified
            .as_ref()
            .map(|(_, pin)| Arc::as_ptr(pin)),
        pin
    );
    assert!(intercept_request(&mut app, &Pending::NewProject));
    let stale = leave::pending(&app).unwrap();
    app.transcription_review.transcripts.text = "Newer exact correction".into();
    leave::update(&mut app);
    assert!(!transition_pending(&app));
    assert_eq!(
        app.transcription_review.transcripts.text,
        "Newer exact correction"
    );
    assert!(intercept_request(&mut app, &Pending::Quit));
    let newer = leave::pending(&app).unwrap();
    assert!(!leave::discard(&mut app, &stale));
    assert!(Arc::ptr_eq(&newer, &leave::pending(&app).unwrap()));
    assert_eq!(
        app.transcription_review.transcripts.text,
        "Newer exact correction"
    );
    assert!(leave::keep(&mut app, &newer));
    app.finish_live_edit();
    dirty_model(&mut app);
    close(&mut app); // The actual hidden-viewer state retains text.
    assert!(has_uncommitted_correction(&app));
    assert!(!app.transcription_review.transcripts.open);
    let before = history(&app);
    let document = app.doc.instance_id();
    assert!(intercept_request(&mut app, &Pending::NewProject));
    let request = leave::pending(&app).unwrap();
    for _ in 0..3 {
        update(&mut app, &ctx);
        assert!(transition_pending(&app));
    }
    assert_eq!(history(&app), before);
    assert!(leave::discard(&mut app, &request));
    assert_eq!(
        app.doc.instance_id(),
        document,
        "request stage retains the ordinary save question"
    );
    assert_eq!(app.state.pending, Some(Pending::NewProject));
    assert_eq!(
        app.transcription_review.transcripts.text,
        fixture.record.analysis.segments[0].reviewed_text
    );
    assert!(!has_uncommitted_correction(&app));
    assert!(!transition_pending(&app));
    assert_eq!(history(&app), before);
    app.state.pending = None; // Ordinary generated Cancel, then a separate close intent.
    app.transcription_review.transcripts.text = "Unapplied close correction".into();
    assert!(intercept_close(&mut app));
    let request = leave::pending(&app).unwrap();
    assert!(leave::discard(&mut app, &request));
    assert_eq!(app.state.pending, Some(Pending::Quit));
    assert_eq!(app.doc.instance_id(), document);
    assert_eq!(history(&app), before);

    let mut app = fixture.app(&ctx);
    dirty_model(&mut app);
    app.transcription_review.transcripts.text = "Perform after ordinary confirmation".into();
    let document = app.doc.instance_id();
    assert!(intercept_perform(&mut app, &Pending::NewProject));
    let request = leave::pending(&app).unwrap();
    assert!(leave::discard(&mut app, &request));
    assert_ne!(
        app.doc.instance_id(),
        document,
        "perform stage does not ask the model-save question again"
    );
    assert!(app.state.pending.is_none());
    assert!(app.root_project().transcripts.records().is_empty());

    let mut app = fixture.app(&ctx);
    app.transcription_review.transcripts.text = "Retain on stale capture".into();
    app.doc.editor.apply_root_untracked(|project| {
        project
            .transcripts
            .correct_text(
                &fixture.record.id,
                &fixture.record.segment_ids[0],
                fixture.record.edit_revision,
                "Externally changed saved row".into(),
            )
            .unwrap();
    });
    let before = history(&app);
    let document = app.doc.instance_id();
    assert!(has_uncommitted_correction(&app));
    assert!(intercept_request(&mut app, &Pending::NewProject));
    assert!(!transition_pending(&app), "no unsafe authority is captured");
    assert_eq!(
        app.transcription_review.transcripts.text,
        "Retain on stale capture"
    );
    assert_eq!(app.doc.instance_id(), document);
    assert_eq!(history(&app), before);
    assert_eq!(
        std::fs::read(&fixture.path).unwrap(),
        b"generated bytes for hashing, never a decoder input"
    );
}
