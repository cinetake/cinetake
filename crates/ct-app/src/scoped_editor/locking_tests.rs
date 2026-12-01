use super::*;
use ct_model::{Clip, ClipSource, EditError, Group, Time, Timeline};

fn fixture() -> (Project, ClipId, ClipId) {
    let mut child = Timeline::with_tracks(1);
    let clip = child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(4.0),
                ClipSource::Color([35, 70, 120, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let mut project = Project::default();
    let group = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(4.0),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_seconds(4.0)),
            ),
        )
        .unwrap();
    project.timeline.tracks[0].locked = true;
    (project, group, clip)
}

#[test]
fn locked_scope_rejects_commands_and_gestures_without_history_changes() {
    let (project, group, clip) = fixture();
    let mut editor = ScopedEditor::new(project.clone());
    editor.focus(vec![group]);
    assert!(editor.is_scope_locked());
    assert_eq!(
        editor.apply_edit("Delete child", |p| p.timeline.delete_clips(&[clip])),
        Err(EditError::Locked)
    );
    let gesture = editor.begin_gesture("Drag child");
    editor.apply_untracked(|p| {
        p.timeline
            .move_clips(&[clip], Time::from_seconds(1.0), 0)
            .unwrap();
    });
    editor.end_gesture(gesture);
    assert_eq!(editor.root_project(), &project);
    assert!(!editor.can_undo());
    assert!(!editor.is_dirty());
    assert_eq!(
        editor.apply_edit("Child track metadata", |p| {
            p.timeline.tracks[0].name = Some("Blocked".into());
            Ok(())
        }),
        Err(EditError::Locked)
    );
    editor
        .apply_root_edit("Project background", |p| {
            p.settings.background = [9, 8, 7, 255];
            Ok(())
        })
        .unwrap();
    assert!(editor.undo());
    assert_eq!(editor.root_project(), &project);
    assert!(!editor.can_undo());
    editor.focus(Vec::new());
    assert!(!editor.is_scope_locked());
    editor
        .apply_edit("Root track metadata", |p| {
            p.timeline.tracks[0].name = Some("Allowed".into());
            Ok(())
        })
        .unwrap();
}

#[test]
fn public_editor_commands_and_live_drags_respect_a_locked_group() {
    use crate::actions::Action;
    use crate::app::tests::{app, harness};
    use crate::ui::groups;
    use egui_kittest::kittest::{NodeT, Queryable};
    let (project, group, child) = fixture();
    let mut h = harness();
    h.run();
    app(&mut h)
        .edit_root("Fixture", |p| {
            *p = project;
            Ok(())
        })
        .unwrap();
    groups::open(app(&mut h), group);
    app(&mut h).state.selection = vec![child];
    app(&mut h).state.playhead = Time::from_seconds(1.0);
    app(&mut h).settings.show_properties = true;
    h.run();
    for axis in ["X", "Y"] {
        let command = crate::ui::properties::commands::Command::AddKey(
            crate::ui::properties::commands::Property::Position,
        )
        .label();
        let label = ct_i18n::tr!("palette-property-axis-key", command = command, axis = axis);
        assert!(h.get_by_label(&label).accesskit_node().is_disabled());
    }
    for property in [
        crate::ui::properties::commands::Property::Scale,
        crate::ui::properties::commands::Property::Rotation,
        crate::ui::properties::commands::Property::Opacity,
    ] {
        let label = crate::ui::properties::commands::Command::AddKey(property).label();
        assert!(h.get_by_label(&label).accesskit_node().is_disabled());
    }
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    for action in [
        Action::Delete,
        Action::Split,
        Action::Duplicate,
        Action::AddTrack,
        Action::TrackSettings,
    ] {
        assert!(!app(&mut h).is_enabled(action), "{action:?}");
        app(&mut h).state.run(action);
        h.run();
    }
    assert!(app(&mut h).is_enabled(Action::Copy));
    assert!(app(&mut h).is_enabled(Action::SaveProject));
    assert!(app(&mut h).is_enabled(Action::PlayPause));
    app(&mut h).edit_clip_live("Direct live drag", child, |clip| {
        clip.start = Time::from_seconds(1.0);
    });
    app(&mut h).finish_live_edit();
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    app(&mut h)
        .edit_root("Unlock parent", |p| {
            p.timeline.tracks[0].locked = false;
            Ok(())
        })
        .unwrap();
    let unlocked = app(&mut h).root_project().clone();
    for action in [Action::Delete, Action::Split, Action::Duplicate] {
        assert!(app(&mut h).is_enabled(action), "{action:?}");
    }
    app(&mut h).state.run(Action::Split);
    h.run();
    assert_eq!(app(&mut h).project().timeline.all_clip_ids().len(), 2);
    app(&mut h).state.run(Action::Undo);
    h.run();
    assert_eq!(app(&mut h).root_project(), &unlocked);
}
