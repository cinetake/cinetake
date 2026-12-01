//! Visible exact-format approvals and selected profile descriptions.
use crate::automation::{app_tests::Fixture, protocol::ExportGrantProfile};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

#[test]
fn compressed_audio_visible_host_grants_and_failed_replacement_preserve_editor() {
    if crate::isolated_ui_test::run() {
        return;
    }
    ct_i18n::set_language(ct_i18n::Language::English);
    let mut fixture = Fixture::new();
    fixture.app.automation.panel.open = true;
    let before = fixture.app.root_project().clone();
    let settings = fixture.app.settings.clone();
    let history = (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.is_dirty(),
    );
    let mut h = Harness::builder()
        .with_size(egui::vec2(1280.0, 1400.0))
        .build_ui_state(
            |ui, state: &mut Option<Fixture>| {
                super::show_window(&mut state.as_mut().unwrap().app, ui.ctx())
            },
            Some(fixture),
        );
    for (profile, extension, label, description, approve) in [
        (
            ExportGrantProfile::AudioM4a,
            "m4a",
            "automation-grant-audio-m4a",
            "automation-audio-m4a-profile",
            crate::automation::grant_audio_m4a as fn(&mut crate::EditorApp, std::path::PathBuf),
        ),
        (
            ExportGrantProfile::AudioMp3,
            "mp3",
            "automation-grant-audio-mp3",
            "automation-audio-mp3-profile",
            crate::automation::grant_audio_mp3 as fn(&mut crate::EditorApp, std::path::PathBuf),
        ),
    ] {
        let label = ct_i18n::tr(label);
        let role = egui::accesskit::Role::Button;
        h.get_by_role_and_label(role, &label).scroll_to_me();
        h.step();
        assert!(
            !h.get_by_role_and_label(role, &label)
                .accesskit_node()
                .is_disabled()
        );
        let output = h
            .state()
            .as_ref()
            .unwrap()
            .path(&format!("visible-approved.{extension}"));
        // The exact entry point used after the visible native save picker.
        approve(&mut h.state_mut().as_mut().unwrap().app, output.clone());
        h.run_steps(3);
        let description = ct_i18n::tr(description);
        h.get_by_label(&description).scroll_to_me();
        h.step();
        let _ = h.get_by_label(&description);
        let view = h.state().as_ref().unwrap().app.automation.view();
        assert_eq!(view.export_profile, Some(profile));
        let display = view.export_destination.unwrap();
        assert!(!output.exists());
        let occupied = h
            .state()
            .as_ref()
            .unwrap()
            .path(&format!("occupied.{extension}"));
        std::fs::write(&occupied, b"compressed output remains").unwrap();
        approve(&mut h.state_mut().as_mut().unwrap().app, occupied.clone());
        h.run_steps(2);
        let view = h.state().as_ref().unwrap().app.automation.view();
        assert_eq!(view.export_profile, Some(profile));
        assert_eq!(view.export_destination.as_deref(), Some(display.as_str()));
        assert!(view.error.is_some());
        assert_eq!(
            std::fs::read(&occupied).unwrap(),
            b"compressed output remains"
        );
    }
    let fixture = h.state_mut().take().unwrap();
    assert_eq!(fixture.app.root_project(), &before);
    assert_eq!(fixture.app.settings, settings);
    assert_eq!(
        (
            fixture.app.doc.editor.revision(),
            fixture.app.doc.editor.undo_id(),
            fixture.app.doc.is_dirty()
        ),
        history
    );
    fixture.close();
}
