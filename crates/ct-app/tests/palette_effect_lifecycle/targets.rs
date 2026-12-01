use super::*;
use ct_model::behavior::{Behavior, BehaviorKind, BehaviorPhase};
use ui::{audio_fx, behaviors, project_props, properties, visual_fx};

fn reject_local_commands(app: &mut EditorApp) {
    let before = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    for command in properties::commands::Command::ALL {
        assert!(!command.enabled(app), "{command:?}");
        command.execute(app);
    }
    for command in visual_fx::commands::Command::ALL {
        assert!(!command.enabled(app), "{command:?}");
        command.execute(app);
    }
    for command in audio_fx::commands::Command::ALL {
        assert!(!command.enabled(app), "{command:?}");
        command.execute(app);
    }
    for command in behaviors::commands::Command::for_selection(app) {
        assert!(!command.enabled(app));
        command.execute(app);
    }
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
}

#[test]
fn absent_selection_local_lock_and_ancestor_lock_are_visible_and_no_op() {
    let _language = english();
    let (_, mut app, id) = app_fixture(clip(false));
    app.state.selection.clear();
    reject_local_commands(&mut app);
    app.state.selection = vec![id];
    app.edit("Lock", |project| {
        project.timeline.tracks[0].locked = true;
        Ok(())
    });
    reject_local_commands(&mut app);
    app.edit("Unlock", |project| {
        project.timeline.tracks[0].locked = false;
        Ok(())
    });
    let group = app
        .edit("Group", |project| project.timeline.group_clips(&[id]))
        .unwrap();
    app.edit_root("Lock ancestor", |project| {
        project.timeline.tracks[0].locked = true;
        Ok(())
    });
    app.doc.editor.focus(vec![group]);
    app.state.selection = vec![id];
    reject_local_commands(&mut app);
    let root_timeline = app.root_project().timeline.clone();
    app.edit_root("Watermark fixture", |project| {
        project.settings.watermark = Some(Default::default());
        Ok(())
    });
    let before = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    let hide = project_props::commands::Command::Hide;
    assert!(
        hide.enabled(&app),
        "root setting is independent of the locked child"
    );
    hide.execute(&mut app);
    assert!(
        !app.root_project()
            .settings
            .watermark
            .as_ref()
            .unwrap()
            .enabled
    );
    assert_eq!(app.root_project().timeline, root_timeline);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
}

fn behaviors_clip() -> Clip {
    let mut source = clip(false);
    let mut first = Behavior::new(BehaviorKind::Fade, BehaviorPhase::Entry, source.duration);
    first.amount = 0.15;
    let mut second = first.clone();
    second.amount = 0.8;
    source.transform.behaviors = vec![
        first,
        second,
        Behavior::new(BehaviorKind::Pulse, BehaviorPhase::During, source.duration),
    ];
    source
}

#[test]
fn duplicate_behavior_targets_remove_only_the_captured_row_and_reject_stale_reuse() {
    let _language = english();
    let (_, mut app, id) = app_fixture(behaviors_clip());
    let targets = behaviors::commands::Command::for_selection(&app);
    assert_eq!(targets.len(), 3);
    assert_ne!(targets[0].stable_id(), targets[1].stable_id());
    assert_ne!(targets[0].label(), targets[1].label());
    let before = app.project().clone();
    let undo = app.doc.editor.undo_id();
    targets[1].execute(&mut app);
    let remaining = &app.project().timeline.clip(id).unwrap().transform.behaviors;
    assert_eq!(
        remaining,
        &vec![
            before.timeline.clip(id).unwrap().transform.behaviors[0].clone(),
            before.timeline.clip(id).unwrap().transform.behaviors[2].clone()
        ]
    );
    let after = app.project().clone();
    let after_undo = app.doc.editor.undo_id();
    assert!(!targets[1].enabled(&app));
    targets[1].execute(&mut app);
    assert_eq!(app.project(), &after);
    assert_eq!(app.doc.editor.undo_id(), after_undo);
    assert!(app.doc.editor.undo());
    assert_eq!(app.project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert!(
        !targets[1].enabled(&app),
        "undo restores values, not stale command authority"
    );
    let target = behaviors::commands::Command::for_selection(&app)[1];
    let revision = app.doc.editor.revision();
    let instance = app.doc.instance_id();
    app.doc = ct_app::document::Document::new(before.clone(), None);
    assert!(revision >= 2, "the fixture must permit a real round trip");
    let original = before.settings.background[0];
    // Recreate the revision collision through actual changes, ending at the
    // identical project. A no-op correctly leaves a clean revision unchanged.
    for step in 0..revision {
        let channel = if step + 1 == revision {
            original
        } else {
            original ^ (1 + (step % 2) as u8)
        };
        assert_ne!(app.project().settings.background[0], channel);
        app.doc.editor.apply_untracked(|project| {
            project.settings.background[0] = channel;
        });
    }
    assert_eq!(app.doc.editor.revision(), revision);
    assert_eq!(app.project(), &before);
    assert_ne!(app.doc.instance_id(), instance);
    assert!(
        !target.enabled(&app),
        "same IDs and revision in a new document are not the same target"
    );
    target.execute(&mut app);
    assert_eq!(app.project(), &before);
    assert_eq!(app.doc.editor.undo_id(), None);
}

#[test]
fn behavior_visible_row_and_dynamic_palette_target_have_identical_undo() {
    let _language = english();
    let (ctx, mut direct, _) = app_fixture(behaviors_clip());
    let label = behaviors::commands::Command::for_selection(&direct)[1].label();
    let before = direct.project().clone();
    let entry = palette_commands::all_for(&direct)
        .into_iter()
        .find(|entry| entry.label() == label)
        .expect("dynamic behavior row in palette");
    assert!(entry.enabled(&direct));
    entry.execute(&mut direct, &ctx);
    let mut ui = harness(behaviors_clip());
    ui.run();
    let undo = ui.state().as_ref().unwrap().doc.editor.undo_id();
    ui.get_by_label(&label).scroll_to_me();
    ui.run();
    ui.get_by_label(&label).click();
    ui.run();
    let app = ui.state_mut().as_mut().unwrap();
    assert_eq!(app.project(), direct.project());
    assert!(app.doc.editor.undo());
    assert_eq!(app.project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
}

#[test]
fn disabled_wrong_media_targets_and_repeated_operations_do_not_create_history() {
    let _language = english();
    let (_, mut app, _) = app_fixture(clip(true));
    let before = app.project().clone();
    let undo = app.doc.editor.undo_id();
    for command in visual_fx::commands::Command::ALL {
        assert!(!command.enabled(&app));
        command.execute(&mut app);
    }
    assert!(
        !properties::commands::Command::AddKey(properties::commands::Property::Scale).enabled(&app)
    );
    assert_eq!(app.project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    let add = properties::commands::Command::AddKey(properties::commands::Property::Volume);
    add.execute(&mut app);
    let after = app.project().clone();
    let undo = app.doc.editor.undo_id();
    assert!(!add.enabled(&app));
    add.execute(&mut app);
    assert_eq!(app.project(), &after);
    assert_eq!(app.doc.editor.undo_id(), undo);
}

#[test]
fn named_effect_presets_preserve_parameters_outside_their_subject() {
    let _language = english();
    use visual_fx::commands::{Command, Preset};
    let mut source = clip(false);
    source.effects.chroma_key = Some(Default::default());
    source.effects.mask = Some(Default::default());
    source.effects.freeze = Some(Default::default());
    source.effects.device_frame = Some(Default::default());
    source.effects.chroma_key.as_mut().unwrap().tolerance = 0.41;
    source.effects.mask.as_mut().unwrap().feather = 17.0;
    source.effects.freeze.as_mut().unwrap().frame = Time::from_seconds(1.25);
    let (_, mut app, id) = app_fixture(source);
    for preset in [
        Preset::KeyBlue,
        Preset::MaskEllipse,
        Preset::MaskInverted,
        Preset::FreezeEllipse,
        Preset::Phone,
        Preset::DeviceLight,
    ] {
        let before = app.project().clone();
        let undo = app.doc.editor.undo_id();
        Command::Preset(preset).execute(&mut app);
        let effects = &app.project().timeline.clip(id).unwrap().effects;
        assert_eq!(effects.chroma_key.as_ref().unwrap().tolerance, 0.41);
        assert_eq!(effects.mask.as_ref().unwrap().feather, 17.0);
        assert_eq!(
            effects.freeze.as_ref().unwrap().frame,
            Time::from_seconds(1.25)
        );
        assert!(app.doc.editor.undo());
        assert_eq!(app.project(), &before);
        assert_eq!(app.doc.editor.undo_id(), undo);
    }
}
