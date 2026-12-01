use super::*;
use ui::{
    project_props::commands as watermark,
    visual_fx::{
        FxKind,
        commands::{Command, Preset},
    },
};

#[test]
fn named_visual_presets_match_existing_buttons_and_do_not_touch_other_effects() {
    let _language = english();
    for (preset, kind, label) in [
        (Preset::KeyBlue, FxKind::ChromaKey, "Blue"),
        (Preset::MaskEllipse, FxKind::Mask, "Ellipse"),
        (Preset::FreezeEllipse, FxKind::FreezeRegion, "Ellipse"),
        (Preset::DeviceLight, FxKind::DeviceFrame, "Light"),
    ] {
        let mut source = clip(false);
        kind.reset(&mut source.effects);
        let (ctx, mut direct, _) = app_fixture(source.clone());
        let before = direct.project().clone();
        run_palette(&mut direct, &ctx, &Command::Preset(preset).label());
        let mut ui = harness(source);
        ui.run();
        let undo = ui.state().as_ref().unwrap().doc.editor.undo_id();
        ui.get_by_role_and_label(egui::accesskit::Role::Button, label)
            .scroll_to_me();
        ui.run();
        ui.get_by_role_and_label(egui::accesskit::Role::Button, label)
            .click();
        ui.run();
        let app = ui.state_mut().as_mut().unwrap();
        assert_eq!(app.project(), direct.project(), "{preset:?}");
        assert!(app.doc.editor.undo());
        assert_eq!(app.project(), &before);
        assert_eq!(app.doc.editor.undo_id(), undo);
    }
}

#[test]
fn freeze_sampling_and_canvas_mode_buttons_match_commands_and_keep_source_clock() {
    let _language = english();
    let mut source = clip(false);
    source.effects.freeze = Some(Default::default());
    source.speed = ct_model::Speed::from_factor(2.0);
    source.duration = Time::from_seconds(3.0);
    let (ctx, mut direct, id) = app_fixture(source.clone());
    let before = direct.project().clone();
    run_palette(&mut direct, &ctx, &Command::SampleFreeze.label());
    assert_eq!(
        direct
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .effects
            .freeze
            .unwrap()
            .frame,
        Time::from_seconds(2.5)
    );
    let mut ui = harness(source);
    ui.run();
    let undo = ui.state().as_ref().unwrap().doc.editor.undo_id();
    ui.get_by_label_contains("Use frame at playhead").click();
    ui.run();
    assert_eq!(ui.state().as_ref().unwrap().project(), direct.project());
    let edit_undo = ui.state().as_ref().unwrap().doc.editor.undo_id();
    ui.get_by_label("Edit on canvas").click();
    ui.run();
    let app = ui.state_mut().as_mut().unwrap();
    assert_eq!(app.state.canvas.region_edit, Some(id));
    assert_eq!(app.doc.editor.undo_id(), edit_undo);
    Command::FinishFreeze.execute(app);
    assert_eq!(app.state.canvas.region_edit, None);
    assert_eq!(app.doc.editor.undo_id(), edit_undo);
    assert!(app.doc.editor.undo());
    assert_eq!(app.project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
}

#[test]
fn watermark_remove_and_visibility_buttons_match_root_palette_commands() {
    let _language = english();
    for (command, button) in [
        (watermark::Command::Hide, "Show"),
        (watermark::Command::Remove, "Remove watermark"),
    ] {
        let (ctx, mut direct, _) = app_fixture(clip(false));
        direct.edit_root("Watermark fixture", |project| {
            project.settings.watermark = Some(Default::default());
            Ok(())
        });
        let before = direct.root_project().clone();
        run_palette(&mut direct, &ctx, &command.label());
        let mut ui = harness(clip(false));
        ui.run();
        let app = ui.state_mut().as_mut().unwrap();
        app.edit_root("Watermark fixture", |project| {
            project.settings.watermark = Some(Default::default());
            Ok(())
        });
        app.state.selection.clear();
        let undo = app.doc.editor.undo_id();
        ui.run();
        if command == watermark::Command::Hide {
            ui.get_by_role_and_label(egui::accesskit::Role::CheckBox, button)
                .click();
        } else {
            ui.get_by_label_contains(button).click();
        }
        ui.run();
        let app = ui.state_mut().as_mut().unwrap();
        assert_eq!(app.root_project(), direct.root_project());
        assert!(app.doc.editor.undo());
        assert_eq!(app.root_project(), &before);
        assert_eq!(app.doc.editor.undo_id(), undo);
    }
}
