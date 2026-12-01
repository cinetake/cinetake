//! Actual grant-window widgets; the native destination picker is never opened.
use crate::automation::{app_tests::Fixture, protocol::ExportGrantProfile};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

#[test]
fn actual_software_mkv_grant_window_button_profile_failed_replacement_and_close() {
    if crate::isolated_ui_test::run() {
        return;
    }
    ct_i18n::set_language(ct_i18n::Language::English);
    let mut fixture = Fixture::new();
    fixture.app.automation.panel.open = true;
    let project = fixture.app.root_project().clone();
    let history = (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
        fixture.app.doc.is_dirty(),
    );
    let settings = fixture.app.settings.clone();
    let destination = fixture.path("approved-software.mkv");
    let occupied = fixture.path("occupied-software.mkv");
    let sentinel = b"Owned existing destination must survive a rejected approval.";
    std::fs::write(&occupied, sentinel).unwrap();
    let video = fixture.path("unused-video.mp4");
    crate::automation::grant_export(&mut fixture.app, video);
    assert_eq!(
        fixture.app.automation.view().export_profile,
        Some(ExportGrantProfile::SoftwareMp4)
    );
    let mut h = Harness::builder()
        .with_size(egui::vec2(1280.0, 1200.0))
        .build_ui_state(
            |ui, state: &mut Option<Fixture>| {
                super::show_window(&mut state.as_mut().unwrap().app, ui.ctx());
            },
            Some(fixture),
        );
    let label = ct_i18n::tr("automation-grant-software-mkv");
    let role = egui::accesskit::Role::Button;
    h.get_by_role_and_label(role, &label).scroll_to_me();
    h.step();
    assert!(
        !h.get_by_role_and_label(role, &label)
            .accesskit_node()
            .is_disabled()
    );
    // Exercise the same runtime entry point used after an explicit picker choice,
    // without opening a native picker or starting an export job in this UI test.
    crate::automation::grant_software_mkv(
        &mut h.state_mut().as_mut().unwrap().app,
        destination.clone(),
    );
    h.run_steps(3);
    let profile_label = ct_i18n::tr("automation-software-mkv-profile");
    h.get_by_label(&profile_label).scroll_to_me();
    h.step();
    let _ = h.get_by_label(&profile_label);
    let view = h.state().as_ref().unwrap().app.automation.view();
    assert_eq!(view.export_profile, Some(ExportGrantProfile::SoftwareMkv));
    let approved_display = view.export_destination.unwrap();
    assert!(
        !destination.exists(),
        "approval alone must not write the MKV"
    );
    crate::automation::grant_software_mkv(
        &mut h.state_mut().as_mut().unwrap().app,
        occupied.clone(),
    );
    h.run_steps(3);
    let view = h.state().as_ref().unwrap().app.automation.view();
    assert_eq!(view.export_profile, Some(ExportGrantProfile::SoftwareMkv));
    assert_eq!(
        view.export_destination.as_deref(),
        Some(approved_display.as_str())
    );
    assert!(view.error.is_some());
    assert_eq!(std::fs::read(&occupied).unwrap(), sentinel);
    assert!(!destination.exists());
    let close_label = ct_i18n::tr("automation-close");
    h.get_by_role_and_label(role, &close_label).scroll_to_me();
    h.step();
    h.get_by_role_and_label(role, &close_label)
        .click_accesskit();
    h.run_steps(2);
    let fixture = h.state_mut().take().unwrap();
    assert!(!fixture.app.automation.panel.open);
    assert_eq!(fixture.app.root_project(), &project);
    assert_eq!(
        (
            fixture.app.doc.editor.revision(),
            fixture.app.doc.editor.undo_id(),
            fixture.app.doc.editor.redo_id(),
            fixture.app.doc.is_dirty()
        ),
        history
    );
    assert_eq!(fixture.app.settings, settings);
    fixture.close();
}
