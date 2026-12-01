//! Source failure keeps the original owner and a single undoable media adoption.

use super::*;
use crate::app::Pending;
use crate::app::tests::{app, harness};
use ct_capture::audio::AudioCaptureError;

#[path = "partial_tests/fixture.rs"]
pub(super) mod fixture;
use fixture::{ERROR, START, Take, media_clips, nested_owner, ready};

#[test]
fn partial_narration_finishes_into_its_original_nested_owner_in_one_undo() {
    let mut h = harness();
    let owner = nested_owner(app(&mut h));
    let take = Take::begin(app(&mut h), true);
    take.fail();
    crate::ui::groups::navigate(app(&mut h), Vec::new());
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let ctx = h.ctx.clone();
    update(app(&mut h), &ctx);
    take.assert_partial(app(&mut h));
    assert_eq!(
        app(&mut h).root_project(),
        &before,
        "finishing alone does not edit"
    );
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    let id = ready(&mut h, &take.path);
    h.step();
    let a = app(&mut h);
    assert!(a.doc.editor.path().is_empty());
    assert!(a.state.narration.pending.is_empty());
    assert!(a.root_project().media(id).is_some());
    assert!(media_clips(&a.root_project().timeline, id).is_empty());
    let child = a.root_project().timeline.at_path(&owner).unwrap();
    let clips = media_clips(child, id);
    assert_eq!(clips.len(), 1);
    assert_eq!(
        clips[0].start, START,
        "parent start and speed cannot retime the take"
    );
    let after = a.root_project().clone();
    assert!(a.doc.editor.undo());
    assert_eq!(
        a.root_project(),
        &before,
        "one undo removes clip and root media"
    );
    assert_eq!(a.doc.editor.undo_id(), undo);
    assert!(a.doc.editor.redo());
    assert_eq!(a.root_project(), &after);
    h.step();
    assert_eq!(
        app(&mut h).root_project(),
        &after,
        "completion is not adopted twice"
    );
    drop(h);
    take.clean();
}

#[test]
fn partial_narration_keeps_media_when_original_ancestor_locks_without_retargeting() {
    let mut h = harness();
    let owner = nested_owner(app(&mut h));
    let take = Take::begin(app(&mut h), true);
    take.fail();
    crate::ui::groups::navigate(app(&mut h), Vec::new());
    app(&mut h)
        .edit_root("Lock original owner", |project| {
            project.timeline.tracks[0].locked = true;
            Ok(())
        })
        .unwrap();
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    finish(app(&mut h));
    take.assert_partial(app(&mut h));
    let id = ready(&mut h, &take.path);
    h.step();
    let a = app(&mut h);
    assert!(
        a.root_project().media(id).is_some(),
        "failed placement retains media"
    );
    assert_eq!(a.root_project().timeline, before.timeline);
    assert!(media_clips(&a.root_project().timeline, id).is_empty());
    assert!(media_clips(a.root_project().timeline.at_path(&owner).unwrap(), id).is_empty());
    let notice = a.state.notice.as_ref().unwrap();
    assert!(notice.is_error);
    assert_eq!(
        notice.text,
        ct_i18n::tr!(
            "narration-not-placed",
            path = take.path.display().to_string()
        )
    );
    assert!(take.path.is_file());
    assert!(a.doc.editor.undo());
    assert_eq!(
        a.root_project(),
        &before,
        "one undo removes only media adoption"
    );
    assert_eq!(a.doc.editor.undo_id(), undo);
    drop(h);
    take.clean();
}

#[test]
fn source_failure_without_pcm_is_visible_and_does_not_import_an_empty_file() {
    let mut h = harness();
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let take = Take::begin(app(&mut h), false);
    take.fail();
    finish(app(&mut h));
    let a = app(&mut h);
    assert!(a.state.narration.session.is_none());
    assert!(a.state.narration.pending.is_empty());
    assert!(a.media.entries().is_empty());
    assert!(!a.player.is_muted());
    assert!(!in_progress(a));
    let notice = a.state.notice.as_ref().unwrap();
    assert!(notice.is_error);
    assert_eq!(
        notice.text,
        ct_i18n::tr!(
            "narration-failed",
            error = AudioCaptureError::Device(ERROR.into()).to_string(),
        )
    );
    assert_eq!(a.root_project(), &before);
    assert_eq!(a.doc.editor.undo_id(), undo);
    assert!(
        !take.path.exists(),
        "header-only fault cannot leave an imported take"
    );
    drop(h);
    take.clean();
}

#[path = "partial_tests/pending.rs"]
mod pending;
