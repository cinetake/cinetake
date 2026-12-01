use super::*;
use crate::ui::markers::commands::Command;

#[test]
fn focused_group_command_uses_local_clip_address_even_with_an_equal_visible_root_point() {
    let Fixture {
        mut app,
        a,
        groups: paths,
        ..
    } = setup();
    groups::navigate(&mut app, vec![paths[0]]);
    assert_eq!(app.doc.editor.path(), [paths[0]]);
    let clip = a.clip.unwrap();
    app.edit("Generated hidden source point", |p| {
        p.timeline
            .set_clip_marker(clip, a.id, ms(5000), "Hidden local point")
    })
    .unwrap();
    markers::open_clip(&mut app, clip, a.id);
    assert_eq!(app.state.markers.selected.as_ref(), Some(&a));
    Command::Close.execute(&mut app);
    let before = app.root_project().clone();
    assert!(
        before
            .timeline
            .resolved_markers()
            .iter()
            .any(|m| m.address == a)
    );
    assert!(
        app.project()
            .timeline
            .resolved_markers()
            .iter()
            .all(|m| m.address != a)
    );
    let mut expected = before.clone();
    expected
        .timeline
        .at_path_mut(&[paths[0]])
        .unwrap()
        .remove_clip_marker(clip, a.id)
        .unwrap();
    let undo = app.doc.editor.undo_id();
    assert!(
        Command::RemoveSelected.enabled(&app),
        "active local source point is stored outside its clip trim"
    );
    Command::RemoveSelected.execute(&mut app);
    assert_eq!(app.root_project(), &expected);
    assert!(app.state.markers.selected.is_none());
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert_eq!(app.doc.editor.path(), [paths[0]]);
}

#[test]
fn stored_nested_timeline_marker_respects_ancestor_lock_and_rejects_missing_ids() {
    let Fixture {
        mut app, groups, ..
    } = setup();
    let group = groups[0];
    let sibling = groups[1];
    let id = app
        .edit("Generated local timeline metadata", |p| {
            let root_id = p.timeline.add_marker(ms(1), "Root namesake");
            // Saved child timelines have their own local ID space. Use the
            // actual root ID explicitly rather than relying on allocator order.
            for (owner, label) in [
                (sibling, "Sibling namesake"),
                (group, "Hidden local timeline marker"),
            ] {
                let child = p.timeline.at_path_mut(&[owner]).unwrap();
                assert!(child.markers.is_empty());
                child.markers.push(ct_model::Marker {
                    id: root_id,
                    time: ms(1),
                    label: label.into(),
                });
            }
            let at = p.timeline.find(group).unwrap();
            let wrapper = &mut p.timeline.tracks[at.track].clips[at.index];
            wrapper.source_in = ms(1000);
            wrapper.duration = ms(3000);
            p.timeline.tracks[at.track].locked = true;
            Ok(root_id)
        })
        .unwrap();
    let address = MarkerAddress {
        path: vec![group],
        clip: None,
        id,
    };
    app.state.markers.selected = Some(address.clone());
    let root = app.root_project().clone();
    root.timeline.validate().unwrap();
    let resolved = root.timeline.resolved_markers();
    assert!(resolved.iter().all(|m| m.address != address));
    assert!(resolved.iter().any(|m| m.label == "Root namesake"));
    assert!(resolved.iter().any(|m| m.label == "Sibling namesake"));
    let saved_id = app.doc.editor.undo_id();
    let playhead = app.state.playhead;
    assert!(
        Command::OpenSelected.enabled(&app),
        "stored locked metadata remains inspectable"
    );
    Command::OpenSelected.execute(&mut app);
    assert!(app.state.markers.open);
    assert!(!Command::RemoveSelected.enabled(&app));
    Command::RemoveSelected.execute(&mut app);
    assert_eq!(app.state.markers.selected.as_ref(), Some(&address));
    assert_eq!(app.root_project(), &root);
    assert_eq!(app.doc.editor.undo_id(), saved_id);
    assert_eq!(app.state.playhead, playhead);

    // The same-numbered root point is still present. It cannot give a stale
    // nested address permission to open or mutate the current project.
    app.edit("Generated external removal", |p| {
        let at = p.timeline.find(group).unwrap();
        p.timeline.tracks[at.track].locked = false;
        p.timeline.at_path_mut(&[group]).unwrap().remove_marker(id)
    })
    .unwrap();
    Command::Close.execute(&mut app);
    let remaining = app.root_project().clone();
    let history = app.doc.editor.undo_id();
    for command in [Command::OpenSelected, Command::RemoveSelected] {
        assert!(!command.enabled(&app));
        command.execute(&mut app);
    }
    assert!(!app.state.markers.open);
    assert_eq!(app.state.markers.selected.as_ref(), Some(&address));
    assert_eq!(app.root_project(), &remaining);
    assert_eq!(app.doc.editor.undo_id(), history);
}
