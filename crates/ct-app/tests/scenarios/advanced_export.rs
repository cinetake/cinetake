use super::*;

pub fn flow() {
    use ct_app::export_presets::{ExportOptions, ExportPreset, Format};
    use egui::accesskit::Role;
    let dir = tempfile::tempdir().unwrap();
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).add_annotation(
        ct_model::Annotation::text("Export fixture"),
        Some(0),
        ct_model::Time::ZERO,
    );
    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    app(&mut h).state.run(Action::Export);
    h.run_idle();
    h.run_steps(3);
    app(&mut h).state.export_dialog.as_mut().unwrap().path = dir.path().join("result.mp4");
    h.get_by_role_and_label(Role::ComboBox, "Preset").click();
    h.run_idle();
    h.get_by_label("Vertical 9:16").scroll_to_me();
    settle(&mut h);
    h.get_by_label("Vertical 9:16").click();
    h.run_idle();
    assert_eq!(
        app(&mut h)
            .state
            .export_dialog
            .as_ref()
            .unwrap()
            .options
            .exact_size,
        Some([1080, 1920])
    );
    // A manual change after a named preset opens the full custom controls.
    h.get_by_label("Best").scroll_to_me();
    h.run_idle();
    h.get_by_label("Best").click();
    h.run_idle();
    assert_eq!(
        app(&mut h)
            .state
            .export_dialog
            .as_ref()
            .unwrap()
            .options
            .format,
        Format::Custom
    );
    h.get_by_role_and_label(Role::ComboBox, "Rate control")
        .scroll_to_me();
    h.run_idle();
    h.get_by_role_and_label(Role::ComboBox, "Rate control")
        .click();
    h.run_idle();
    h.get_by_label("Variable bitrate (VBR)").scroll_to_me();
    settle(&mut h);
    h.get_by_label("Variable bitrate (VBR)").click();
    h.run_idle();
    let options = &mut app(&mut h).state.export_dialog.as_mut().unwrap().options;
    options.hardware = false;
    options.exact_size = Some([640, 360]);
    let ctx = h.ctx.clone();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        app(&mut h).set_language(&ctx, Some(language));
        h.run_steps(3);
        h.run_idle();
        h.get_by_role_and_label(Role::ComboBox, &ct_i18n::tr("export-container"))
            .scroll_to_me();
        h.run_idle();
        screenshot(&mut h, &format!("phase10d-export-{suffix}"));
    }
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_steps(3);
    h.run_idle();
    app(&mut h)
        .state
        .export_dialog
        .as_mut()
        .unwrap()
        .options
        .exact_size = Some([641, 360]);
    h.run_steps(3);
    h.run_idle();
    assert!(
        h.get_all_by_role_and_label(Role::Button, "Export")
            .last()
            .unwrap()
            .accesskit_node()
            .is_disabled()
    );
    h.get_by_label("Cancel").click();
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    web_to_custom(&mut h, dir.path());
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    app(&mut h).state.run(Action::Export);
    h.run_idle();
    let dialog = app(&mut h).state.export_dialog.as_mut().unwrap();
    dialog.options = ExportOptions {
        format: Format::AudioFlac,
        preset: ExportPreset::Custom,
        ..Default::default()
    };
    dialog.path = dir.path().join("ui-audio.flac");
    h.run_steps(3);
    h.run_idle();
    h.get_all_by_role_and_label(Role::Button, "Export")
        .last()
        .unwrap()
        .click();
    run_until(&mut h, |a| {
        a.state
            .export_run
            .as_ref()
            .is_some_and(|run| run.is_finished())
    });
    assert!(dir.path().join("ui-audio.flac").is_file());
    h.get_by_label("OK").click();
    h.run_idle();
}

fn web_to_custom(h: &mut Harness<'static, Option<EditorApp>>, directory: &std::path::Path) {
    use ct_engine::export::PassMode;
    use egui::accesskit::Role;
    app(h).state.run(Action::Export);
    settle(h);
    app(h).state.export_dialog.as_mut().unwrap().path = directory.join("custom-web.mp4");
    for (field, value) in [
        ("Preset", "Web · MP4 fast start"),
        ("Preset", "Custom"),
        ("Container", "WebM"),
        ("Video codec", "VP9"),
        ("Audio codec", "Opus"),
        ("Rate control", "Variable bitrate (VBR)"),
    ] {
        h.get_by_role_and_label(Role::ComboBox, field)
            .scroll_to_me();
        settle(h);
        h.get_by_role_and_label(Role::ComboBox, field).click();
        settle(h);
        h.get_by_role_and_label(Role::Button, value).scroll_to_me();
        settle(h);
        h.get_by_role_and_label(Role::Button, value).click();
        settle(h);
    }
    h.get_by_role_and_label(Role::CheckBox, "Two-pass encoding")
        .scroll_to_me();
    settle(h);
    h.get_by_role_and_label(Role::CheckBox, "Two-pass encoding")
        .click();
    settle(h);
    let options = &app(h).state.export_dialog.as_ref().unwrap().options;
    assert!(!options.fast_start);
    assert!(!options.hardware);
    assert_eq!(options.encoding().passes, PassMode::Two);
    assert!(
        !h.get_all_by_role_and_label(Role::Button, "Export")
            .last()
            .unwrap()
            .accesskit_node()
            .is_disabled(),
        "Web to VP9 two-pass has no hidden incompatible flags"
    );
    h.get_by_role_and_label(Role::Button, "Cancel").click();
    settle(h);
}

fn settle(h: &mut Harness<'static, Option<EditorApp>>) {
    h.run_steps(3);
    h.run_idle();
}
