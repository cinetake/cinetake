//! Private marker-reveal ownership controls. Generated model data only.

use super::{Reveal, request, take_reveal};
use crate::{
    EditorApp,
    document::Document,
    ui::{groups, markers},
};
use ct_model::{Clip, ClipId, ClipSource, Group, MarkerAddress, Project, Time};
use egui::Context;

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

struct Fixture {
    app: EditorApp,
    a: MarkerAddress,
    b: MarkerAddress,
    groups: [ClipId; 2],
}

fn setup() -> Fixture {
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    let mut project = Project::default();
    let mut addresses = Vec::new();
    for (track, time, label) in [(0, ms(1000), "A"), (1, ms(2000), "B")] {
        let clip = project
            .timeline
            .insert_clip(
                track,
                Clip::new(
                    Time::ZERO,
                    ms(4000),
                    ClipSource::Color([31, 47, 63, 255]),
                    Time::ZERO,
                    Some(ms(6000)),
                ),
            )
            .unwrap();
        let id = project.timeline.add_clip_marker(clip, time, label).unwrap();
        addresses.push(MarkerAddress {
            path: Vec::new(),
            clip: Some(clip),
            id,
        });
    }
    assert_eq!(
        addresses[0].id, addresses[1].id,
        "distinct clips deliberately use equal local marker IDs"
    );
    let child = project.timeline.clone();
    let mut groups = Vec::new();
    for start in [8000, 13000] {
        let id = project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    ms(start),
                    ms(4000),
                    ClipSource::Group(Box::new(Group::new(child.clone()))),
                    Time::ZERO,
                    Some(ms(4000)),
                ),
            )
            .unwrap();
        groups.push(id);
    }
    project.timeline.validate().unwrap();
    app.doc = Document::new(project, None);
    app.state.playhead = ms(37);
    app.state.timeline.range = Some((ms(23), ms(901)));
    Fixture {
        app,
        a: addresses[0].clone(),
        b: addresses[1].clone(),
        groups: [groups[0], groups[1]],
    }
}

#[derive(Debug, PartialEq)]
struct Snapshot {
    project: Project,
    document: u64,
    epoch: u64,
    revision: u64,
    path: Vec<ClipId>,
    undo: Option<u64>,
    redo: Option<u64>,
    dirty: bool,
    selected: Option<MarkerAddress>,
    playhead: Time,
    range: Option<(Time, Time)>,
    open: bool,
}

fn snapshot(app: &EditorApp) -> Snapshot {
    Snapshot {
        project: app.root_project().clone(),
        document: app.doc.instance_id(),
        epoch: app.doc.editor.identity_epoch(),
        revision: app.doc.editor.revision(),
        path: app.doc.editor.path().to_vec(),
        undo: app.doc.editor.undo_id(),
        redo: app.doc.editor.redo_id(),
        dirty: app.doc.is_dirty(),
        selected: app.state.markers.selected.clone(),
        playhead: app.state.playhead,
        range: app.state.timeline.range,
        open: app.state.markers.open,
    }
}

fn arm(app: &mut EditorApp, address: &MarkerAddress) {
    app.state.markers.selected = Some(address.clone());
    request(app, address);
    assert!(app.state.markers.reveal.is_some());
}

fn take_without_edit(app: &mut EditorApp, expected: Option<&MarkerAddress>) {
    let before = snapshot(app);
    assert_eq!(take_reveal(app).as_ref(), expected);
    assert!(
        app.state.markers.reveal.is_none(),
        "valid and invalid requests are consumed once"
    );
    assert_eq!(
        snapshot(app),
        before,
        "reveal consumption must not edit, select or seek"
    );
}

#[test]
fn explicit_open_commands_rearm_once_and_close_cancels_pending_reveal() {
    let Fixture { mut app, a, .. } = setup();
    let root = app.root_project().clone();
    markers::open_address(&mut app, a.clone());
    assert!(app.state.markers.open);
    assert_eq!(app.state.markers.selected.as_ref(), Some(&a));
    take_without_edit(&mut app, Some(&a));
    take_without_edit(&mut app, None);
    assert!(markers::commands::Command::OpenSelected.enabled(&app));
    markers::commands::Command::OpenSelected.execute(&mut app);
    take_without_edit(&mut app, Some(&a));
    markers::commands::Command::OpenSelected.execute(&mut app);
    assert!(app.state.markers.reveal.is_some());
    markers::commands::Command::Close.execute(&mut app);
    assert!(!app.state.markers.open);
    assert_eq!(app.state.markers.selected.as_ref(), Some(&a));
    take_without_edit(&mut app, None);
    arm(&mut app, &a);
    app.state.markers.cancel_reveal();
    take_without_edit(&mut app, None);
    assert_eq!(app.root_project(), &root);
    assert!(!app.doc.editor.can_undo());
}

#[test]
fn selected_address_matches_clip_and_nested_path_not_only_local_marker_id() {
    let Fixture {
        mut app,
        a,
        b,
        groups,
    } = setup();
    arm(&mut app, &a);
    app.state.markers.selected = Some(b);
    take_without_edit(&mut app, None);
    app.state.markers.selected = Some(a.clone());
    take_without_edit(&mut app, None);
    let mut nested = a.clone();
    nested.path = vec![groups[0]];
    assert!(
        app.project()
            .timeline
            .resolved_markers()
            .iter()
            .any(|m| m.address == nested)
    );
    arm(&mut app, &a);
    app.state.markers.selected = Some(nested.clone());
    take_without_edit(&mut app, None);
    arm(&mut app, &nested);
    take_without_edit(&mut app, Some(&nested));
}

#[test]
fn equal_project_document_replacement_rejects_the_old_owner() {
    let Fixture { mut app, a, .. } = setup();
    arm(&mut app, &a);
    let document = app.doc.instance_id();
    app.doc = Document::new(app.root_project().clone(), None);
    assert_ne!(app.doc.instance_id(), document);
    assert_eq!(
        (app.doc.editor.identity_epoch(), app.doc.editor.revision()),
        (0, 0)
    );
    take_without_edit(&mut app, None);
    arm(&mut app, &a);
    take_without_edit(&mut app, Some(&a));
}

#[test]
fn each_captured_owner_field_is_checked_independently() {
    let Fixture {
        mut app, a, groups, ..
    } = setup();
    // Deliberately isolate guards which real navigation/history can invalidate
    // together. These are private capability checks, not simulated user actions.
    let faults: [fn(&mut Reveal); 3] = [
        |r| r.document = r.document.wrapping_add(1),
        |r| r.epoch = r.epoch.wrapping_add(1),
        |r| r.revision = r.revision.wrapping_add(1),
    ];
    for fault in faults {
        arm(&mut app, &a);
        fault(app.state.markers.reveal.as_mut().unwrap());
        take_without_edit(&mut app, None);
    }
    arm(&mut app, &a);
    app.state.markers.reveal.as_mut().unwrap().path = vec![groups[0]];
    take_without_edit(&mut app, None);
    arm(&mut app, &a);
    take_without_edit(&mut app, Some(&a));
}

#[test]
fn ordinary_reused_clip_marker_id_invalidates_the_old_revision() {
    let Fixture { mut app, a, .. } = setup();
    arm(&mut app, &a);
    let epoch = app.doc.editor.identity_epoch();
    let revision = app.doc.editor.revision();
    let replacement = app
        .edit("Replace marker", |project| {
            let clip = a.clip.unwrap();
            project.timeline.remove_clip_marker(clip, a.id)?;
            project
                .timeline
                .add_clip_marker(clip, ms(3000), "Replacement")
        })
        .unwrap();
    assert_eq!(
        replacement, a.id,
        "actual ordinary edit reuses the removed maximum ID"
    );
    assert_eq!(app.doc.editor.identity_epoch(), epoch);
    assert_ne!(app.doc.editor.revision(), revision);
    take_without_edit(&mut app, None);
    arm(&mut app, &a);
    take_without_edit(&mut app, Some(&a));
}

#[test]
fn time_edits_and_real_history_roundtrip_do_not_revive_old_intent() {
    let Fixture { mut app, b, .. } = setup();
    arm(&mut app, &b);
    let original = app.root_project().clone();
    app.edit("Move marker before neighbor", |project| {
        project
            .timeline
            .set_clip_marker(b.clip.unwrap(), b.id, ms(500), "Moved")
    })
    .unwrap();
    assert_eq!(app.project().timeline.resolved_markers()[0].address, b);
    take_without_edit(&mut app, None);
    arm(&mut app, &b);
    take_without_edit(&mut app, Some(&b));
    let moved = app.root_project().clone();
    arm(&mut app, &b);
    let epoch = app.doc.editor.identity_epoch();
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &moved);
    assert!(app.doc.editor.identity_epoch() > epoch);
    take_without_edit(&mut app, None);
    arm(&mut app, &b);
    take_without_edit(&mut app, Some(&b));
}

#[test]
fn group_navigation_does_not_store_marker_intent_in_local_views() {
    let Fixture {
        mut app,
        a,
        groups: paths,
        ..
    } = setup();
    let root = app.root_project().clone();
    markers::open_address(&mut app, a.clone());
    for path in [vec![paths[0]], vec![paths[1]], vec![paths[0]], Vec::new()] {
        groups::navigate(&mut app, path);
        assert!(app.state.markers.selected.is_none());
        assert!(!app.state.markers.open);
        assert!(
            app.state.markers.reveal.is_none(),
            "saved views must not restore old marker intent"
        );
        take_without_edit(&mut app, None);
        assert!(
            app.project()
                .timeline
                .resolved_markers()
                .iter()
                .any(|m| m.address == a)
        );
        markers::open_address(&mut app, a.clone());
        assert!(app.state.markers.reveal.is_some());
    }
    assert_eq!(app.root_project(), &root);
    assert!(!app.doc.editor.can_undo());
    assert!(!app.doc.is_dirty());
}

#[test]
fn unresolved_trimmed_selection_loses_only_scroll_intent_and_remains_editable() {
    let Fixture { mut app, a, .. } = setup();
    app.edit("Hide marker beyond current trim", |project| {
        project
            .timeline
            .set_clip_marker(a.clip.unwrap(), a.id, ms(5000), "Hidden but owned")
    })
    .unwrap();
    assert!(
        !app.project()
            .timeline
            .resolved_markers()
            .iter()
            .any(|m| m.address == a)
    );
    assert!(markers::editable(&app, &a));
    arm(&mut app, &a);
    // take validates owner/selection only; show performs its single resolved-row
    // lookup, finds no row, and must not erase the selected metadata.
    let before = snapshot(&app);
    let ctx = Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| super::show(ui, &mut app));
    output.textures_delta.clear();
    assert!(app.state.markers.reveal.is_none());
    assert_eq!(snapshot(&app), before);
    let stored = &app
        .project()
        .timeline
        .clip(a.clip.unwrap())
        .unwrap()
        .markers[0];
    assert_eq!(
        (stored.id, stored.source_time, stored.label.as_str()),
        (a.id, ms(5000), "Hidden but owned")
    );
    app.edit("Bring marker back", |project| {
        project
            .timeline
            .set_clip_marker(a.clip.unwrap(), a.id, ms(1000), "Returned")
    })
    .unwrap();
    assert_eq!(app.state.markers.selected.as_ref(), Some(&a));
    assert!(
        app.project()
            .timeline
            .resolved_markers()
            .iter()
            .any(|m| m.address == a && m.time == ms(1000))
    );
    arm(&mut app, &a);
    take_without_edit(&mut app, Some(&a));
}

mod stored_palette;
