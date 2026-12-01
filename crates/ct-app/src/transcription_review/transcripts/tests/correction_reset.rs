//! Session text cleanup only: hash fixtures never enter a decoder or speech model.
use super::*;
use crate::transcription_review::transcripts::document_leave as leave;

#[derive(Debug, PartialEq)]
struct Snapshot {
    project: Project,
    document: u64,
    revision: u64,
    undo: Option<u64>,
    redo: Option<u64>,
    dirty: bool,
    selection: Vec<ct_model::ClipId>,
    playhead: Time,
    range: Option<(Time, Time)>,
    live: bool,
    pin: Option<*const verification::SourcePin>,
    preview: bool,
    job: bool,
    cancelled: bool,
    status: Option<&'static str>,
}
fn snapshot(app: &EditorApp) -> Snapshot {
    let view = &app.transcription_review.transcripts;
    Snapshot {
        project: app.root_project().clone(),
        document: app.doc.instance_id(),
        revision: app.doc.editor.revision(),
        undo: app.doc.editor.undo_id(),
        redo: app.doc.editor.redo_id(),
        dirty: app.doc.is_dirty(),
        selection: app.state.selection.clone(),
        playhead: app.state.playhead,
        range: app.state.timeline.range,
        live: app.has_open_live_edit(),
        pin: view.verified.as_ref().map(|(_, pin)| Arc::as_ptr(pin)),
        preview: span_review::can_clear_preview(app),
        job: view.job.is_some(),
        cancelled: view.job.as_ref().is_some_and(|job| job.is_cancelled()),
        status: view.status,
    }
}

#[test]
fn explicit_local_correction_reset_preserves_history_pin_preview_job_and_refuses_stale_authority() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let ctx = Context::default();
    let mut app = fixture.app(&ctx);
    assert!(!can_discard_correction(&app));
    assert!(!request_discard_correction(&mut app));
    assert!(verify(&mut app, &ctx));
    finish(&mut app, &ctx);
    let previous_range = Some((Time(3), Time(9)));
    app.state.timeline.range = previous_range;
    assert!(span_review::mark_start(&mut app));
    assert!(span_review::mark_end(&mut app));
    assert!(span_review::preview(&mut app));
    assert_ne!(app.state.timeline.range, previous_range);

    // Reuse the existing owned held-hash worker seam, without fake readiness.
    let stamp = authority::Stamp::capture(&app, fixture.record.id).unwrap();
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    app.transcription_review.transcripts.job = Some(
        verification::Job::start(stamp, &ctx, move |path, token| {
            let pin = verification::SourcePin::open(path, token)?;
            entered_tx.send(()).unwrap();
            release_rx.recv().map_err(|_| "released".to_string())?;
            assert!(!token.load(std::sync::atomic::Ordering::Relaxed));
            Ok(pin)
        })
        .unwrap(),
    );
    entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    app.transcription_review.transcripts.text.clear(); // Empty is dirty, not absent work.
    app.reopen_live_edit(app.doc.editor.undo_id(), "Retain existing gesture");
    let before = snapshot(&app);
    assert!(before.pin.is_some() && before.preview && before.job && before.live);
    assert!(
        can_discard_correction(&app),
        "no idle/verified requirement is added"
    );
    assert!(request_discard_correction(&mut app));
    let first = leave::pending(&app).unwrap();
    assert!(!can_discard_correction(&app));
    assert!(!request_discard_correction(&mut app));
    assert!(Arc::ptr_eq(&first, &leave::pending(&app).unwrap()));
    assert_eq!(snapshot(&app), before);
    assert!(leave::keep(&mut app, &first));
    assert_eq!(app.transcription_review.transcripts.text, "");
    assert_eq!(snapshot(&app), before);

    assert!(request_discard_correction(&mut app));
    let reset = leave::pending(&app).unwrap();
    app.transcription_review.transcripts.open = false; // Already-owned question can remain visible.
    assert!(!can_discard_correction(&app));
    assert!(!request_discard_correction(&mut app));
    assert!(Arc::ptr_eq(&reset, &leave::pending(&app).unwrap()));
    assert!(leave::discard(&mut app, &reset));
    assert_eq!(
        app.transcription_review.transcripts.text,
        fixture.record.analysis.segments[0].reviewed_text
    );
    assert_ne!(
        app.transcription_review.transcripts.text,
        fixture.record.analysis.segments[0].original_text
    );
    assert!(!transition_pending(&app));
    assert!(
        app.state.pending.is_none(),
        "reset never invents New or Quit"
    );
    assert_eq!(snapshot(&app), before);
    span_review::clear_preview(&mut app);
    assert_eq!(
        app.state.timeline.range, previous_range,
        "the original preview owner survives reset"
    );
    app.transcription_review.transcripts.open = true;
    app.finish_live_edit();
    release_tx.send(()).unwrap();
    finish(&mut app, &ctx);

    // Runtime text cleanup remains available without a source file or a verified pin.
    let mut app = fixture.app(&ctx);
    let absent = fixture._dir.path().join("declared-missing-source.bin");
    assert!(!absent.exists());
    app.doc
        .editor
        .apply_root_untracked(|project| project.media[0].path = absent);
    app.transcription_review.transcripts.text = " Retain literal spaces \n".into();
    assert!(app.transcription_review.transcripts.verified.is_none());
    assert!(app.transcription_review.runtime.is_none());
    assert!(can_discard_correction(&app));
    let before = snapshot(&app);
    assert!(request_discard_correction(&mut app));
    let stale = leave::pending(&app).unwrap();
    app.transcription_review.transcripts.text = "Newer local correction".into();
    assert!(!leave::discard(&mut app, &stale));
    assert_eq!(
        app.transcription_review.transcripts.text,
        "Newer local correction"
    );
    assert_eq!(snapshot(&app), before);
    assert!(request_discard_correction(&mut app));
    let current = leave::pending(&app).unwrap();
    assert!(!leave::discard(&mut app, &stale));
    assert!(Arc::ptr_eq(&current, &leave::pending(&app).unwrap()));
    assert!(leave::discard(&mut app, &current));
    assert_eq!(
        app.transcription_review.transcripts.text,
        fixture.record.analysis.segments[0].reviewed_text
    );
    assert_eq!(snapshot(&app), before);

    app.transcription_review.transcripts.text = "Retain after external saved-row edit".into();
    assert!(request_discard_correction(&mut app));
    let stale = leave::pending(&app).unwrap();
    app.doc.editor.apply_root_untracked(|project| {
        project
            .transcripts
            .correct_text(
                &fixture.record.id,
                &fixture.record.segment_ids[0],
                fixture.record.edit_revision,
                "Changed stored reviewed text".into(),
            )
            .unwrap();
    });
    let before = snapshot(&app);
    assert!(!leave::discard(&mut app, &stale));
    assert_eq!(
        app.transcription_review.transcripts.text,
        "Retain after external saved-row edit"
    );
    assert!(
        !can_discard_correction(&app),
        "dirty but unsafe displayed-record capture refuses"
    );
    assert!(!request_discard_correction(&mut app));
    assert_eq!(snapshot(&app), before);

    let mut app = fixture.app(&ctx);
    app.transcription_review.transcripts.text = "Retain on equal-numbered new owner".into();
    assert!(request_discard_correction(&mut app));
    let stale = leave::pending(&app).unwrap();
    let replacement = app.doc.editor.clone();
    app.doc.editor = replacement;
    open(&mut app);
    select_record(&mut app, fixture.record.id);
    app.transcription_review.transcripts.text = "New owner's local correction".into();
    let before = snapshot(&app);
    assert!(!leave::discard(&mut app, &stale));
    assert_eq!(
        app.transcription_review.transcripts.text,
        "New owner's local correction"
    );
    assert_eq!(snapshot(&app), before);
    assert_eq!(
        std::fs::read(&fixture.path).unwrap(),
        b"generated bytes for hashing, never a decoder input"
    );
}
