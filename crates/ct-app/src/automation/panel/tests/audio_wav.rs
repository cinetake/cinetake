//! The real visible grant/profile widgets; native picker itself is not invoked.
use crate::automation::{app_tests::Fixture, protocol::ExportGrantProfile};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

#[test]
fn audio_wav_visible_host_grant_profile_and_failed_replacement_are_inert() {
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
    let output = fixture.path("visible-approved.wav");
    let occupied = fixture.path("occupied.wav");
    std::fs::write(&occupied, b"old WAV remains").unwrap();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1280.0, 1200.0))
        .build_ui_state(
            |ui, state: &mut Option<Fixture>| {
                super::show_window(&mut state.as_mut().unwrap().app, ui.ctx())
            },
            Some(fixture),
        );
    let label = ct_i18n::tr("automation-grant-audio-wav");
    let role = egui::accesskit::Role::Button;
    h.get_by_role_and_label(role, &label).scroll_to_me();
    h.step();
    assert!(
        !h.get_by_role_and_label(role, &label)
            .accesskit_node()
            .is_disabled()
    );
    // Same host entry point used after an explicit visible native picker choice.
    crate::automation::grant_audio_wav(&mut h.state_mut().as_mut().unwrap().app, output.clone());
    h.run_steps(3);
    let profile = ct_i18n::tr("automation-audio-wav-profile");
    h.get_by_label(&profile).scroll_to_me();
    h.step();
    let _ = h.get_by_label(&profile);
    let view = h.state().as_ref().unwrap().app.automation.view();
    assert_eq!(view.export_profile, Some(ExportGrantProfile::AudioWav));
    let display = view.export_destination.unwrap();
    assert!(!output.exists());
    crate::automation::grant_audio_wav(&mut h.state_mut().as_mut().unwrap().app, occupied.clone());
    h.run_steps(2);
    let view = h.state().as_ref().unwrap().app.automation.view();
    assert_eq!(view.export_profile, Some(ExportGrantProfile::AudioWav));
    assert_eq!(view.export_destination.as_deref(), Some(display.as_str()));
    assert!(view.error.is_some());
    assert_eq!(std::fs::read(&occupied).unwrap(), b"old WAV remains");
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
