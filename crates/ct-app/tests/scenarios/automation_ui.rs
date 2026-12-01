//! Actual session controls; exact grants supplied programmatically. Native file
//! pickers and transport/client commands are covered separately by Root's flow.
use super::*;
use crate::failure_artifacts::FailureArtifacts;
use egui::accesskit::Role;

fn click(h: &mut Harness<'static, Option<EditorApp>>, key: &str) {
    let text = ct_i18n::tr(key);
    h.get_by_role_and_label(Role::Button, &text).scroll_to_me();
    // Publish the post-scroll widget bounds before choosing a pointer target.
    // A shared session keeps repainting, so drive the layout with fixed steps.
    h.run_steps(4);
    let button = h.get_by_role_and_label(Role::Button, &text);
    assert!(!button.accesskit_node().is_disabled(), "enabled {key}");
    button.click();
    h.step();
    h.step();
}

pub fn flow() {
    let owned = FailureArtifacts::new("ct-automation-ui-");
    let save = owned.path().join("approved-copy.ctproj");
    let export = owned.path().join("approved-export.mp4");
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 960.0));
    h.run_idle();
    app(&mut h)
        .edit("Generated automation clip", |project| {
            project.timeline.insert_clip(
                0,
                ct_model::Clip::new(
                    ct_model::Time::ZERO,
                    ct_model::Time::from_millis(1000),
                    ct_model::ClipSource::Color([50, 100, 150, 255]),
                    ct_model::Time::ZERO,
                    None,
                ),
            )?;
            Ok(())
        })
        .unwrap();
    assert!(!app(&mut h).automation.view().enabled);
    let before = app(&mut h).root_project().clone();
    let settings = serde_json::to_value(&app(&mut h).settings).unwrap();
    click(&mut h, "automation-title");
    assert!(app(&mut h).automation.panel.open);
    assert!(!app(&mut h).automation.view().enabled);
    click(&mut h, "automation-share");
    run_until(&mut h, |app| app.automation.view().enabled);
    assert!(!app(&mut h).automation.panel.reveal_secret);
    assert!(app(&mut h).automation.credential_secret().is_some());
    assert!(!app(&mut h).automation.view().connected);
    ct_app::automation::grant_save(app(&mut h), save.clone());
    ct_app::automation::grant_export(app(&mut h), export.clone());
    h.step();
    let view = app(&mut h).automation.view();
    assert_eq!(
        view.save_destination.as_deref(),
        Some(save.to_string_lossy().as_ref())
    );
    assert_eq!(
        view.export_destination.as_deref(),
        Some(export.to_string_lossy().as_ref())
    );
    assert!(
        !save.exists() && !export.exists(),
        "a grant must not create output bytes"
    );
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(
        serde_json::to_value(&app(&mut h).settings).unwrap(),
        settings
    );
    click(&mut h, "automation-disable");
    run_until(&mut h, |app| {
        let view = app.automation.view();
        !view.enabled && !view.retiring
    });
    assert!(app(&mut h).automation.credential_secret().is_none());
    assert!(!app(&mut h).automation.panel.reveal_secret);
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(
        serde_json::to_value(&app(&mut h).settings).unwrap(),
        settings
    );
    // The native window close control and the explicit footer share this label.
    let label = ct_i18n::tr("automation-close");
    let buttons: Vec<_> = h.get_all_by_role_and_label(Role::Button, &label).collect();
    assert_eq!(buttons.len(), 2);
    buttons.last().unwrap().click();
    h.step();
    h.step();
    assert!(!app(&mut h).automation.panel.open);
}

/// Approval exercises real buttons; file paths replace native picker interaction.
/// No Open/Import wire command is sent by this scenario.
pub fn input_grants() {
    use ct_model::Project;
    // Accepted input pins live for the process, not just this harness/session.
    // Keep these owned generated files under target; never attempt early deletion.
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let parent = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    std::fs::create_dir_all(parent).unwrap();
    let owned = parent.join(format!(
        "ct-automation-input-ui-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir(&owned).unwrap();
    let project_path = owned.join("approved-project.ctproj");
    Project::default().save(&project_path).unwrap();
    let first = owned.join("first.bmp");
    let second = owned.join("second.bmp");
    // Two generated 2x2, 24-bit BMP files; approval does not import them.
    let mut bmp = vec![0_u8; 70];
    bmp[..2].copy_from_slice(b"BM");
    bmp[2..6].copy_from_slice(&70_u32.to_le_bytes());
    bmp[10..14].copy_from_slice(&54_u32.to_le_bytes());
    bmp[14..18].copy_from_slice(&40_u32.to_le_bytes());
    bmp[18..22].copy_from_slice(&2_u32.to_le_bytes());
    bmp[22..26].copy_from_slice(&2_u32.to_le_bytes());
    bmp[26..28].copy_from_slice(&1_u16.to_le_bytes());
    bmp[28..30].copy_from_slice(&24_u16.to_le_bytes());
    bmp[34..38].copy_from_slice(&16_u32.to_le_bytes());
    bmp[54..].fill(64);
    std::fs::write(&first, &bmp).unwrap();
    std::fs::write(&second, &bmp).unwrap();
    let lut = owned.join("approved.cube");
    let lut_bytes = b"LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n";
    std::fs::write(&lut, lut_bytes).unwrap();
    let effect = owned.join("approved.ctfx");
    let effect_bytes = br#"{"version":1,"profile":"clip-color-v1","name":"Approved GUI effect","author":"Generated GUI author","license":"CC0-1.0","expression":"vec3f(1.0) - rgb","parameters":[],"required_capabilities":["clip-color"]}"#;
    std::fs::write(&effect, effect_bytes).unwrap();
    let project_bytes = std::fs::read(&project_path).unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 1080.0));
    h.run_idle();
    let original = app(&mut h).root_project().clone();
    let revision = app(&mut h).doc.editor.revision();
    let instance = app(&mut h).doc.instance_id();
    let settings = serde_json::to_value(&app(&mut h).settings).unwrap();
    click(&mut h, "automation-title");
    click(&mut h, "automation-share");
    run_until(&mut h, |a| a.automation.view().enabled);

    ct_app::automation::choose_project(app(&mut h), project_path.clone());
    h.step();
    let pending = app(&mut h).automation.view().pending_input.unwrap();
    assert!(pending.error.is_none(), "{:?}", pending.error);
    assert_eq!(pending.paths.len(), 1, "only the resource-free project");
    assert!(pending.paths[0].contains("approved-project.ctproj"));
    h.get_by_label(&pending.paths[0]).scroll_to_me();
    h.step();
    h.get_by_label(&pending.paths[0]);
    click(&mut h, "automation-cancel-input");
    assert!(app(&mut h).automation.view().pending_input.is_none());
    assert!(app(&mut h).automation.view().project_input.is_none());
    ct_app::automation::choose_project(app(&mut h), project_path.clone());
    h.step();
    click(&mut h, "automation-approve-input");
    assert!(app(&mut h).automation.view().pending_input.is_none());
    assert!(app(&mut h).automation.view().project_input.is_some());

    ct_app::automation::choose_media(app(&mut h), vec![first.clone(), second.clone()]);
    h.step();
    let pending = app(&mut h).automation.view().pending_input.unwrap();
    assert!(pending.error.is_none(), "{:?}", pending.error);
    assert_eq!(pending.paths.len(), 2);
    for file in ["first.bmp", "second.bmp"] {
        let text = pending.paths.iter().find(|p| p.contains(file)).unwrap();
        h.get_by_label(text).scroll_to_me();
        h.step();
        h.get_by_label(text);
    }
    click(&mut h, "automation-cancel-input");
    assert!(app(&mut h).automation.view().media_input.is_none());
    ct_app::automation::choose_media(app(&mut h), vec![first.clone(), second.clone()]);
    h.step();
    click(&mut h, "automation-approve-input");
    assert!(app(&mut h).automation.view().pending_input.is_none());
    assert!(app(&mut h).automation.view().media_input.is_some());
    // LUT paths also replace only the native picker; the explicit approval and
    // cancellation controls are exercised through their real pointer widgets.
    ct_app::automation::choose_lut(app(&mut h), lut.clone());
    h.run_steps(3);
    assert!(
        app(&mut h)
            .automation
            .view()
            .lut_input
            .as_ref()
            .unwrap()
            .grant
            .is_none()
    );
    click(&mut h, "automation-cancel-lut");
    assert!(app(&mut h).automation.view().lut_input.is_none());
    ct_app::automation::choose_lut(app(&mut h), lut.clone());
    h.run_steps(3);
    click(&mut h, "automation-approve-lut");
    run_until(&mut h, |a| {
        a.automation
            .view()
            .lut_input
            .as_ref()
            .and_then(|v| v.grant)
            .is_some()
    });
    let grant = app(&mut h)
        .automation
        .view()
        .lut_input
        .unwrap()
        .grant
        .unwrap();
    let ready = ct_i18n::tr!("automation-lut-ready", grant = grant.to_string());
    h.get_by_label(&ready).scroll_to_me();
    h.run_steps(4);
    h.get_by_label(&ready);
    click(&mut h, "automation-cancel-lut");
    let view = app(&mut h).automation.view();
    assert!(view.lut_input.is_none());
    assert!(
        view.project_input.is_some() && view.media_input.is_some(),
        "LUT cancellation never revokes other purposes"
    );
    assert_eq!(std::fs::read(&lut).unwrap(), lut_bytes);
    // Pure bounded parsing precedes approval so exact publisher declarations
    // are visible. Choosing a path only substitutes for the native picker.
    ct_app::automation::choose_color_effect(app(&mut h), effect.clone());
    run_until(&mut h, |a| {
        a.automation
            .view()
            .color_effect_input
            .as_ref()
            .is_some_and(|v| v.state == ct_app::automation::ColorEffectInputState::Review)
    });
    let view = app(&mut h).automation.view().color_effect_input.unwrap();
    assert_eq!(view.name.as_deref(), Some("Approved GUI effect"));
    assert_eq!(view.author.as_deref(), Some("Generated GUI author"));
    assert_eq!(view.license.as_deref(), Some("CC0-1.0"));
    assert!(
        view.grant.is_none(),
        "parsed metadata is not an approval grant"
    );
    for label in ["Approved GUI effect", "Generated GUI author", "CC0-1.0"] {
        h.get_by_label(label).scroll_to_me();
        h.run_steps(4);
        h.get_by_label(label);
    }
    click(&mut h, "automation-cancel-color-effect");
    assert!(app(&mut h).automation.view().color_effect_input.is_none());
    ct_app::automation::choose_color_effect(app(&mut h), effect.clone());
    run_until(&mut h, |a| {
        a.automation
            .view()
            .color_effect_input
            .as_ref()
            .is_some_and(|v| v.state == ct_app::automation::ColorEffectInputState::Review)
    });
    click(&mut h, "automation-approve-color-effect");
    let view = app(&mut h).automation.view().color_effect_input.unwrap();
    assert_eq!(view.state, ct_app::automation::ColorEffectInputState::Ready);
    let grant = view
        .grant
        .expect("only explicit Approve grants the package");
    let ready = ct_i18n::tr!("automation-color-effect-ready", grant = grant.to_string());
    h.get_by_label(&ready).scroll_to_me();
    h.run_steps(4);
    h.get_by_label(&ready);
    click(&mut h, "automation-cancel-color-effect");
    let view = app(&mut h).automation.view();
    assert!(view.color_effect_input.is_none());
    assert!(view.project_input.is_some() && view.media_input.is_some());
    assert_eq!(std::fs::read(&effect).unwrap(), effect_bytes);

    assert_eq!(app(&mut h).root_project(), &original);
    assert_eq!(app(&mut h).doc.editor.revision(), revision);
    assert_eq!(app(&mut h).doc.instance_id(), instance);
    assert!(app(&mut h).media.entries().is_empty());
    assert_eq!(std::fs::read(&project_path).unwrap(), project_bytes);
    assert_eq!(std::fs::read(&first).unwrap(), bmp);
    assert_eq!(std::fs::read(&second).unwrap(), bmp);
    assert_eq!(
        serde_json::to_value(&app(&mut h).settings).unwrap(),
        settings
    );
    click(&mut h, "automation-disable");
    assert!(
        !app(&mut h).automation.view().enabled,
        "Disable revokes access"
    );
    run_until(&mut h, |a| {
        !a.automation.view().enabled && !a.automation.view().retiring
    });
    assert!(app(&mut h).automation.view().project_input.is_none());
    assert!(app(&mut h).automation.view().media_input.is_none());
}

#[path = "automation_ui/html_grant.rs"]
mod html_grant;

#[path = "automation_ui/scorm_grant.rs"]
mod scorm_grant;
