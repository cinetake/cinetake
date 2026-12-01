//! Private reveal identity controls; install as captions/list/tests.rs.
//! Generated model data only. No painting, decoding, files or devices.

use super::{request, take_reveal};
use crate::{
    EditorApp,
    document::Document,
    ui::{captions, groups},
};
use ct_model::{
    Clip, ClipSource, Group, Project, Time,
    captions::{CaptionFormat, CaptionId},
};
use egui::Context;

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

fn project() -> (Project, [CaptionId; 3]) {
    let mut project = Project::default();
    // Deliberately separate creation order/IDs from visible time order.
    let late = project
        .timeline
        .captions
        .add(ms(3_000), ms(4_000), "Late Ω".into());
    let early = project
        .timeline
        .captions
        .add(ms(1_000), ms(1_900), "Early Б".into());
    let middle = project
        .timeline
        .captions
        .add(ms(2_000), ms(2_900), "Middle α".into());
    (project, [late, early, middle])
}

fn setup() -> (EditorApp, [CaptionId; 3]) {
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    let (project, ids) = project();
    app.doc = Document::new(project, None);
    app.state.playhead = ms(37);
    app.state.timeline.range = Some((ms(23), ms(901)));
    (app, ids)
}

#[derive(Debug, PartialEq)]
struct Snapshot {
    project: Project,
    revision: u64,
    epoch: u64,
    undo: Option<u64>,
    redo: Option<u64>,
    dirty: bool,
    selected: Option<CaptionId>,
    playhead: Time,
    range: Option<(Time, Time)>,
}

fn snapshot(app: &EditorApp) -> Snapshot {
    Snapshot {
        project: app.root_project().clone(),
        revision: app.doc.editor.revision(),
        epoch: app.doc.editor.identity_epoch(),
        undo: app.doc.editor.undo_id(),
        redo: app.doc.editor.redo_id(),
        dirty: app.doc.is_dirty(),
        selected: app.state.timeline.captions.selected,
        playhead: app.state.playhead,
        range: app.state.timeline.range,
    }
}

fn take_without_edit(app: &mut EditorApp, expected: Option<usize>) {
    let before = snapshot(app);
    assert_eq!(take_reveal(app), expected);
    assert_eq!(
        snapshot(app),
        before,
        "consuming view intent must not edit or seek"
    );
}

#[test]
fn reveal_uses_current_sorted_id_once_and_same_selection_does_not_rearm() {
    let (mut app, [late, early, _]) = setup();
    captions::select(&mut app, Some(late));
    captions::select(&mut app, Some(late));
    take_without_edit(&mut app, Some(2));
    take_without_edit(&mut app, None);
    captions::select(&mut app, Some(late));
    take_without_edit(&mut app, None);
    captions::select(&mut app, Some(early));
    take_without_edit(&mut app, Some(0));
    captions::select(&mut app, Some(late));
    captions::select(&mut app, None);
    take_without_edit(&mut app, None);
}

#[test]
fn timing_sort_invalidates_old_intent_and_new_selection_follows_the_same_id() {
    let (mut app, [late, _, _]) = setup();
    captions::select(&mut app, Some(late));
    app.edit("Move caption before neighbors", |project| {
        let cue = project.timeline.captions.cue_mut(late).unwrap();
        cue.start = ms(500);
        cue.end = ms(900);
        project.timeline.captions.sort();
        Ok(())
    })
    .unwrap();
    assert_eq!(app.project().timeline.captions.cues[0].id, late);
    // Strict revision ownership deliberately rejects an intervening edit.
    take_without_edit(&mut app, None);
    captions::select(&mut app, None);
    captions::select(&mut app, Some(late));
    take_without_edit(&mut app, Some(0));
    assert_eq!(
        app.doc.editor.undo_label(),
        Some("Move caption before neighbors")
    );
}

#[test]
fn equal_document_ids_and_invalid_selection_cannot_revive_old_intent() {
    let (mut app, [late, early, _]) = setup();
    captions::select(&mut app, Some(late));
    let prior_document = app.doc.instance_id();
    app.doc = Document::new(app.root_project().clone(), None);
    assert_ne!(app.doc.instance_id(), prior_document);
    assert_eq!(app.doc.editor.revision(), 0);
    assert_eq!(app.doc.editor.identity_epoch(), 0);
    take_without_edit(&mut app, None);
    request(&mut app, late);
    take_without_edit(&mut app, Some(2));

    request(&mut app, late);
    // Simulate an independently restored view selection without rearming intent.
    app.state.timeline.captions.selected = Some(early);
    take_without_edit(&mut app, None);
    app.state.timeline.captions.selected = Some(late);
    take_without_edit(&mut app, None);
    app.state.timeline.captions.selected = Some(CaptionId(u64::MAX));
    request(&mut app, CaptionId(u64::MAX));
    take_without_edit(&mut app, None);
}

#[test]
fn ordinary_delete_and_add_reusing_highest_id_rejects_pending_target() {
    let (mut app, [_, _, middle]) = setup();
    captions::select(&mut app, Some(middle));
    let epoch = app.doc.editor.identity_epoch();
    let replacement = app
        .edit("Replace highest caption ID", |project| {
            project
                .timeline
                .captions
                .cues
                .retain(|cue| cue.id != middle);
            Ok(project
                .timeline
                .captions
                .add(ms(5_000), ms(6_000), "Different cue".into()))
        })
        .unwrap();
    assert_eq!(
        replacement, middle,
        "actual model allocation reuses the removed maximum"
    );
    assert_eq!(app.doc.editor.identity_epoch(), epoch);
    take_without_edit(&mut app, None);
    captions::select(&mut app, None);
    captions::select(&mut app, Some(replacement));
    take_without_edit(&mut app, Some(2));
}

#[test]
fn actual_import_same_selected_id_and_history_roundtrip_discard_stale_intent() {
    let (mut app, [late, _, _]) = setup();
    captions::select(&mut app, Some(late));
    let original = app.root_project().clone();
    captions::import_text(
        &mut app,
        "WEBVTT\n\n00:00:00.100 --> 00:00:00.900\nImported replacement\n",
        CaptionFormat::WebVtt,
    )
    .unwrap();
    assert_eq!(app.state.timeline.captions.selected, Some(late));
    assert_eq!(
        app.project().timeline.captions.cue(late).unwrap().text,
        "Imported replacement"
    );
    take_without_edit(&mut app, None);
    let imported = app.root_project().clone();
    request(&mut app, late);
    let epoch = app.doc.editor.identity_epoch();
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &imported);
    assert!(app.doc.editor.identity_epoch() > epoch);
    take_without_edit(&mut app, None);
    request(&mut app, late);
    take_without_edit(&mut app, Some(0));
    assert_eq!(app.doc.editor.undo_label(), Some("Import captions"));
}

#[test]
fn group_local_views_preserve_selection_but_never_pending_reveal() {
    let (mut app, [late, _, _]) = setup();
    let mut root = app.root_project().clone();
    let child = root.timeline.clone();
    let mut paths = Vec::new();
    for start in [10_000, 15_000] {
        let id = root
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    ms(start),
                    ms(4_000),
                    ClipSource::Group(Box::new(Group::new(child.clone()))),
                    Time::ZERO,
                    Some(ms(4_000)),
                ),
            )
            .unwrap();
        paths.push(vec![id]);
    }
    root.timeline.validate().unwrap();
    app.doc = Document::new(root, None);
    captions::select(&mut app, Some(late));
    let original = app.root_project().clone();
    assert!(app.state.timeline.captions.reveal.is_some());
    groups::navigate(&mut app, paths[0].clone());
    assert_eq!(app.state.timeline.captions.selected, None);
    assert!(app.project().timeline.captions.cue(late).is_some());
    take_without_edit(&mut app, None);
    captions::select(&mut app, Some(late));
    assert!(app.state.timeline.captions.reveal.is_some());
    groups::navigate(&mut app, paths[1].clone());
    captions::select(&mut app, Some(late));
    take_without_edit(&mut app, Some(2));
    groups::navigate(&mut app, paths[0].clone());
    assert_eq!(app.state.timeline.captions.selected, Some(late));
    assert!(
        app.state.timeline.captions.reveal.is_none(),
        "saved child view must not restore pending intent"
    );
    take_without_edit(&mut app, None);
    groups::navigate(&mut app, Vec::new());
    assert_eq!(app.state.timeline.captions.selected, Some(late));
    assert!(
        app.state.timeline.captions.reveal.is_none(),
        "saved root view must not restore pending intent"
    );
    take_without_edit(&mut app, None);
    assert_eq!(app.root_project(), &original);
    assert!(!app.doc.editor.can_undo());
    assert!(!app.doc.is_dirty());
}
