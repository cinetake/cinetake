//! Explicit existing Preview profile; programmatic grants replace native pickers.
use super::*;
use ct_app::automation::protocol::ExportGrantProfile;
use serde_json::json;

#[test]
fn local_automation_scorm_preview_grant_panel_profiles_and_disable_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    for (profile, name) in [
        (ExportGrantProfile::SoftwareMp4, "software_mp4"),
        (ExportGrantProfile::OfflineHtml, "offline_html"),
        (ExportGrantProfile::Scorm12Preview, "scorm12_preview"),
    ] {
        assert_eq!(serde_json::to_value(profile).unwrap(), json!(name));
        assert_eq!(
            serde_json::from_value::<ExportGrantProfile>(json!(name)).unwrap(),
            profile
        );
    }
    for bad in [
        json!({"scorm12_preview":null}),
        json!({"scorm12_preview":{}}),
        json!("Scorm12Preview"),
        json!("scorm12"),
        json!(0),
        json!(null),
    ] {
        assert!(serde_json::from_value::<ExportGrantProfile>(bad).is_err());
    }
    let owned = FailureArtifacts::new("ct-automation-scorm-ui-");
    let mp4 = owned.path().join("approved.mp4");
    let html = owned.path().join("approved-html.zip");
    let scorm = owned.path().join("approved-preview.zip");
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 1080.0));
    h.run_idle();
    let original = app(&mut h).root_project().clone();
    let history = (
        app(&mut h).doc.editor.revision(),
        app(&mut h).doc.editor.undo_id(),
    );
    let settings = serde_json::to_value(&app(&mut h).settings).unwrap();
    click(&mut h, "automation-title");
    let label = ct_i18n::tr("automation-grant-scorm-preview");
    h.get_by_role_and_label(Role::Button, &label).scroll_to_me();
    h.run_steps(4);
    assert!(
        h.get_by_role_and_label(Role::Button, &label)
            .accesskit_node()
            .is_disabled()
    );
    click(&mut h, "automation-share");
    run_until(&mut h, |a| a.automation.view().enabled);
    h.get_by_role_and_label(Role::Button, &label).scroll_to_me();
    h.run_steps(4);
    assert!(
        !h.get_by_role_and_label(Role::Button, &label)
            .accesskit_node()
            .is_disabled()
    );
    ct_app::automation::grant_export(app(&mut h), mp4.clone());
    assert_eq!(
        app(&mut h).automation.view().export_profile,
        Some(ExportGrantProfile::SoftwareMp4)
    );
    ct_app::automation::grant_html_export(app(&mut h), html.clone());
    assert_eq!(
        app(&mut h).automation.view().export_profile,
        Some(ExportGrantProfile::OfflineHtml)
    );
    ct_app::automation::grant_scorm_preview_export(app(&mut h), scorm.clone());
    h.run_steps(3);
    let view = app(&mut h).automation.view();
    assert_eq!(
        view.export_profile,
        Some(ExportGrantProfile::Scorm12Preview)
    );
    assert_eq!(
        view.export_destination.as_deref(),
        Some(scorm.to_string_lossy().as_ref())
    );
    assert!(view.error.is_none());
    let help = ct_i18n::tr("automation-scorm-preview-profile");
    h.get_by_label(&help).scroll_to_me();
    h.run_steps(4);
    h.get_by_label(&help);
    assert!(
        !mp4.exists() && !html.exists() && !scorm.exists(),
        "granting publishes no output"
    );
    assert_eq!(app(&mut h).root_project(), &original);
    assert_eq!(
        (
            app(&mut h).doc.editor.revision(),
            app(&mut h).doc.editor.undo_id()
        ),
        history
    );
    assert_eq!(
        serde_json::to_value(&app(&mut h).settings).unwrap(),
        settings
    );
    click(&mut h, "automation-disable");
    run_until(&mut h, |a| {
        let v = a.automation.view();
        !v.enabled && !v.retiring
    });
    assert_eq!(app(&mut h).automation.view().export_profile, None);
    assert_eq!(app(&mut h).automation.view().export_destination, None);
    h.get_by_role_and_label(Role::Button, &label).scroll_to_me();
    h.run_steps(4);
    assert!(
        h.get_by_role_and_label(Role::Button, &label)
            .accesskit_node()
            .is_disabled()
    );
    assert_eq!(app(&mut h).root_project(), &original);
    assert_eq!(
        (
            app(&mut h).doc.editor.revision(),
            app(&mut h).doc.editor.undo_id()
        ),
        history
    );
    ct_i18n::set_language(Language::English);
}
