//! Fresh generated-source reviews exercise actual owner/selection/focus guards.
//! No playback device or user media is used; Root runs these native readers.
use super::*;
use crate::silence_review::batch::{self, BatchError};
use ct_model::{ClipId, ClipSource, Project};
use std::path::PathBuf;

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

#[derive(Debug, PartialEq)]
struct Snapshot {
    project: Project,
    undo: Option<u64>,
    redo: Option<u64>,
    revision: u64,
    epoch: u64,
    document: u64,
    owner: crate::scoped_editor::EditorOwner,
    focus: Vec<ClipId>,
    path: Option<PathBuf>,
    dirty: bool,
    selection: Vec<ClipId>,
    range: Option<(Time, Time)>,
    playhead: Time,
    settings: crate::settings::Settings,
}

impl Snapshot {
    fn of(app: &EditorApp) -> Self {
        Self {
            project: app.root_project().clone(),
            undo: app.doc.editor.undo_id(),
            redo: app.doc.editor.redo_id(),
            revision: app.doc.editor.revision(),
            epoch: app.doc.editor.identity_epoch(),
            document: app.doc.instance_id(),
            owner: app.doc.editor.owner(),
            focus: app.doc.editor.path().to_vec(),
            path: app.doc.path.clone(),
            dirty: app.doc.is_dirty(),
            selection: app.state.selection.clone(),
            range: app.state.timeline.range,
            playhead: app.state.playhead,
            settings: app.settings.clone(),
        }
    }
}

fn history_in_both_directions(app: &mut EditorApp) {
    app.edit("Existing accepted edit", |project| {
        project.timeline.tracks[0].name = Some("Existing accepted track".into());
        Ok(())
    })
    .unwrap();
    app.edit("Existing redo edit", |project| {
        project.timeline.tracks[0].name = Some("Existing redo track".into());
        Ok(())
    })
    .unwrap();
    assert!(app.doc.editor.undo());
    assert!(app.doc.editor.can_undo());
    assert!(app.doc.editor.can_redo());
}

fn marked_ready(app: &mut EditorApp, ctx: &Context) {
    ready(app, ctx);
    select(app, 0);
    assert!(adjust(app, true, ms(5050)));
    assert!(adjust(app, false, ms(5150)));
    assert_eq!(current_cut(app), Ok(ms(5050)..ms(5150)));
    batch::mark_current(app).unwrap();
    assert_eq!(batch::marked_count(app), 1);
    assert_eq!(batch::can_apply(app), Ok(()));
}

fn stale_apply_preserves_all(app: &mut EditorApp) {
    let before = Snapshot::of(app);
    assert_eq!(current_cut(app), Err(CutError::Stale));
    apply(app);
    assert_eq!(Snapshot::of(app), before);
    assert_eq!(
        batch::apply_marked(app),
        Err(BatchError::Cut(CutError::Stale))
    );
    assert_eq!(Snapshot::of(app), before);
}

fn assert_revoked(app: &EditorApp) {
    assert_eq!(app.silence_review.phase(), Phase::Stale);
    assert!(app.silence_review.job.is_none());
    assert!(app.silence_review.ranges().is_empty());
    assert_eq!(batch::marked_count(app), 0);
    assert!(app.silence_review.reveal_result.is_none());
    assert!(!app.silence_review.scroll_to_results);
}

fn settled_status(app: &EditorApp, ticket: &Ticket) -> Status {
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    loop {
        let status = app.silence_review.worker.as_ref().unwrap().status(ticket);
        if !matches!(status, Status::Pending) {
            return status;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "ticket status stayed contended"
        );
        std::thread::yield_now();
    }
}

#[test]
fn equal_numbered_public_editor_replacement_rejects_single_and_batch_without_poll() {
    let fixture = fixture::Fixture::new();
    let (ctx, mut app) = setup(&fixture);
    history_in_both_directions(&mut app);
    marked_ready(&mut app, &ctx);
    let source = std::fs::read(&fixture.path).unwrap();
    let original = Snapshot::of(&app);
    let old_stamp = identity::current(&app).unwrap();
    // Clone intentionally retains public counters, focus, complete root and both
    // histories while allocating a distinct strong ScopedEditor owner.
    app.doc.editor = app.doc.editor.clone();
    let replacement = Snapshot::of(&app);
    assert_ne!(replacement.owner, original.owner);
    assert_eq!(replacement.project, original.project);
    assert_eq!(replacement.document, original.document);
    assert_eq!(replacement.revision, original.revision);
    assert_eq!(replacement.epoch, original.epoch);
    assert_eq!(replacement.undo, original.undo);
    assert_eq!(replacement.redo, original.redo);
    assert_eq!(replacement.focus, original.focus);
    assert_ne!(identity::current(&app).unwrap(), old_stamp);
    stale_apply_preserves_all(&mut app);
    update(&mut app, &ctx);
    assert_revoked(&app);
    assert_eq!(Snapshot::of(&app), replacement);
    assert_eq!(std::fs::read(&fixture.path).unwrap(), source);
}

#[test]
fn actual_selection_away_and_back_revokes_review_marks_and_ticket_immediately() {
    let fixture = fixture::Fixture::new();
    let (ctx, mut app) = setup(&fixture);
    let selected = app.state.selection[0];
    let other = app
        .edit("Second selectable clip", |project| {
            let mut clip = project.timeline.clip(selected).unwrap().clone();
            clip.start = ms(7000);
            project.timeline.insert_clip(0, clip)
        })
        .unwrap();
    history_in_both_directions(&mut app);
    marked_ready(&mut app, &ctx);
    let before = Snapshot::of(&app);
    let ticket = app.silence_review.job.as_ref().unwrap().ticket.clone();
    app.set_selection(vec![other]);
    assert_revoked(&app);
    assert!(matches!(settled_status(&app, &ticket), Status::Cancelled));
    assert!(
        app.silence_review.worker.is_some(),
        "revocation retains worker custody"
    );
    app.set_selection(vec![selected]);
    assert_revoked(&app);
    assert_eq!(
        Snapshot::of(&app),
        before,
        "selection roundtrip is no model/history/range edit"
    );
    stale_apply_preserves_all(&mut app);
}

#[test]
fn actual_group_focus_away_and_back_does_not_revive_local_quiet_cuts() {
    let fixture = fixture::Fixture::new();
    let (ctx, mut app) = setup(&fixture);
    let child = app.state.selection[0];
    let mut project = app.root_project().clone();
    let inner = std::mem::take(&mut project.timeline);
    project.timeline.add_track(0);
    let group = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                ms(30_000),
                ms(6000),
                ClipSource::Group(Box::new(ct_model::Group::new(inner))),
                Time::ZERO,
                Some(ms(6000)),
            ),
        )
        .unwrap();
    app.doc = crate::document::Document::new(project, None);
    app.set_selection(vec![group]);
    crate::ui::groups::open(&mut app, group);
    app.set_selection(vec![child]);
    history_in_both_directions(&mut app);
    marked_ready(&mut app, &ctx);
    let before = Snapshot::of(&app);
    crate::ui::groups::navigate(&mut app, vec![]);
    assert_revoked(&app);
    crate::ui::groups::navigate(&mut app, vec![group]);
    assert_eq!(app.state.selection, vec![child]);
    assert_revoked(&app);
    let after = Snapshot::of(&app);
    assert_eq!(after.project, before.project);
    assert_eq!(after.owner, before.owner);
    assert_eq!(after.epoch, before.epoch);
    assert_eq!(after.undo, before.undo);
    assert_eq!(after.redo, before.redo);
    assert_eq!(after.focus, before.focus);
    assert_eq!(after.range, before.range);
    assert_eq!(after.playhead, before.playhead);
    stale_apply_preserves_all(&mut app);
}

#[test]
fn true_selection_and_breadcrumb_noops_keep_fresh_review_and_existing_history() {
    let fixture = fixture::Fixture::new();
    let (ctx, mut app) = setup(&fixture);
    history_in_both_directions(&mut app);
    marked_ready(&mut app, &ctx);
    let before = Snapshot::of(&app);
    let stamp = identity::current(&app).unwrap();
    let ranges = app.silence_review.ranges().to_vec();
    let ticket = app.silence_review.job.as_ref().unwrap().ticket.clone();
    let selection = app.state.selection.clone();
    app.set_selection(selection);
    crate::ui::groups::navigate(&mut app, vec![]);
    assert_eq!(Snapshot::of(&app), before);
    assert_eq!(identity::current(&app).unwrap(), stamp);
    assert_eq!(app.silence_review.phase(), Phase::Ready);
    assert_eq!(app.silence_review.ranges(), ranges);
    assert_eq!(batch::marked_count(&app), 1);
    assert_eq!(current_cut(&app), Ok(ms(5050)..ms(5150)));
    assert_eq!(batch::can_apply(&app), Ok(()));
    assert!(matches!(settled_status(&app, &ticket), Status::Ready(_)));
}
