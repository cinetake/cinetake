//! Adopting an already-open source must not replace another take or bypass locks.

use super::partial_tests::fixture::{media_clips, nested_owner, ready};
use super::*;
use crate::app::tests::{app, harness};

#[path = "begin_tests/fixture.rs"]
mod fixture;
use fixture::{Snapshot, Source, begin_at_end, held_pointer, rejected};

#[test]
fn active_source_rejects_a_second_recorder_without_losing_the_first_owner() {
    let mut h = harness();
    let owner = nested_owner(app(&mut h));
    let (mut first, recorder) = Source::new();
    let start = begin_at_end(app(&mut h), recorder);
    first.send_pcm();
    first.clock.pause();
    crate::ui::groups::navigate(app(&mut h), Vec::new());
    // Even the deliberately unguarded baseline must not play timeline audio.
    app(&mut h).state.playhead = app(&mut h).timeline_end();
    let first_elapsed = app(&mut h)
        .state
        .narration
        .session
        .as_ref()
        .unwrap()
        .recorder
        .elapsed();
    let before = Snapshot::of(app(&mut h));
    let (mut second, recorder) = Source::new();
    let returned = rejected(app(&mut h), recorder);
    before.assert_unchanged(app(&mut h));
    let session = app(&mut h).state.narration.session.as_ref().unwrap();
    assert_eq!(session.recorder.output(), first.path);
    assert_eq!(session.recorder.elapsed(), first_elapsed);
    assert!(!session.playing);
    assert!(first.clock.is_paused());
    second.verify_returned(returned);

    finish(app(&mut h));
    first.assert_pcm();
    let id = ready(&mut h, &first.path);
    h.step();
    let a = app(&mut h);
    assert!(media_clips(&a.root_project().timeline, id).is_empty());
    let clips = media_clips(a.root_project().timeline.at_path(&owner).unwrap(), id);
    assert_eq!(clips.len(), 1);
    assert_eq!(clips[0].start, start);
    assert!(a.doc.editor.undo());
    assert_eq!(a.root_project(), &before.project);
    assert_eq!(a.doc.editor.undo_id(), before.undo);
    drop(h);
    first.clean();
    second.clean();
}

#[test]
fn ready_take_rejects_another_source_and_keeps_its_pending_owner_and_live_edit() {
    let mut h = harness();
    let owner = nested_owner(app(&mut h));
    let (mut first, recorder) = Source::new();
    let start = begin_at_end(app(&mut h), recorder);
    first.send_pcm();
    finish(app(&mut h));
    first.assert_pcm();
    let id = ready(&mut h, &first.path);
    crate::ui::groups::navigate(app(&mut h), Vec::new());
    app(&mut h).state.playhead = app(&mut h).timeline_end();
    app(&mut h).edit_project_live_from_start(
        egui::Id::new("pending take adoption guard"),
        "Unchanged drag",
        |_| Ok(()),
    );
    held_pointer(&mut h, true);
    assert!(app(&mut h).is_dragging_edit());
    assert!(app(&mut h).root_project().media(id).is_none());
    assert_eq!(app(&mut h).state.narration.pending.len(), 1);
    let before = Snapshot::of(app(&mut h));
    let (mut second, recorder) = Source::new();
    let returned = rejected(app(&mut h), recorder);
    before.assert_unchanged(app(&mut h));
    assert!(
        app(&mut h).is_dragging_edit(),
        "rejection cannot finish another gesture"
    );
    assert!(app(&mut h).state.narration.session.is_none());
    assert_eq!(app(&mut h).state.narration.pending.len(), 1);
    assert_eq!(app(&mut h).state.narration.pending[0].path, first.path);
    second.verify_returned(returned);

    held_pointer(&mut h, false);
    let a = app(&mut h);
    assert!(a.state.narration.pending.is_empty());
    assert!(media_clips(&a.root_project().timeline, id).is_empty());
    let clips = media_clips(a.root_project().timeline.at_path(&owner).unwrap(), id);
    assert_eq!(clips.len(), 1);
    assert_eq!(clips[0].start, start);
    assert!(a.doc.editor.undo());
    assert_eq!(a.root_project(), &before.project);
    assert_eq!(a.doc.editor.undo_id(), before.undo);
    drop(h);
    first.clean();
    second.clean();
}

#[test]
fn locked_ancestor_rejects_the_source_before_clock_player_or_history_changes() {
    let mut h = harness();
    nested_owner(app(&mut h));
    app(&mut h)
        .edit_root("Lock narration owner", |project| {
            project.timeline.tracks[0].locked = true;
            Ok(())
        })
        .unwrap();
    assert!(app(&mut h).is_focused_scope_locked());
    app(&mut h).state.playhead = app(&mut h).timeline_end();
    app(&mut h).player.set_muted(false);
    let before = Snapshot::of(app(&mut h));
    let (mut source, recorder) = Source::new();
    let returned = rejected(app(&mut h), recorder);
    before.assert_unchanged(app(&mut h));
    assert!(app(&mut h).state.narration.session.is_none());
    assert!(app(&mut h).state.narration.pending.is_empty());
    assert!(app(&mut h).media.entries().is_empty());
    source.verify_returned(returned);
    drop(h);
    source.clean();
}

#[test]
fn an_already_open_source_can_begin_without_enumerating_a_microphone_catalog() {
    let mut h = harness();
    assert!(app(&mut h).state.narration.microphones.is_none());
    assert!(!commands::Command::Start.enabled(app(&mut h)));
    let before = Snapshot::of(app(&mut h));
    let (mut source, recorder) = Source::new();
    let start = begin_at_end(app(&mut h), recorder);
    source.send_pcm();
    assert!(app(&mut h).state.narration.microphones.is_none());
    assert!(app(&mut h).state.narration.monitor.is_none());
    assert!(!app(&mut h).player.is_playing());
    finish(app(&mut h));
    source.assert_pcm();
    let id = ready(&mut h, &source.path);
    h.step();
    let a = app(&mut h);
    let clips = media_clips(&a.root_project().timeline, id);
    assert_eq!(clips.len(), 1);
    assert_eq!(clips[0].start, start);
    assert!(a.doc.editor.undo());
    assert_eq!(a.root_project(), &before.project);
    assert_eq!(a.doc.editor.undo_id(), before.undo);
    drop(h);
    source.clean();
}
