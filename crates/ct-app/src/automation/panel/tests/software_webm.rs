//! Real visible host approval/profile widgets, without invoking a native picker.
use crate::automation::{app_tests::Fixture, protocol::ExportGrantProfile};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

#[test]
fn software_webm_visible_host_button_profile_failed_replacement_preserve_editor() {
    if crate::isolated_ui_test::run() {
        return;
    }
    ct_i18n::set_language(ct_i18n::Language::English);
    let mut f = Fixture::new();
    f.app.automation.panel.open = true;
    let before = f.app.root_project().clone();
    let settings = f.app.settings.clone();
    let history = (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    );
    let parent = std::fs::canonicalize(f.path("output.webm").parent().unwrap()).unwrap();
    let output = parent.join("approved.webm");
    let occupied = parent.join("occupied.webm");
    std::fs::write(&occupied, b"old WebM remains").unwrap();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1280.0, 1500.0))
        .build_ui_state(
            |ui, state: &mut Option<Fixture>| {
                super::show_window(&mut state.as_mut().unwrap().app, ui.ctx())
            },
            Some(f),
        );
    let role = egui::accesskit::Role::Button;
    let label = ct_i18n::tr("automation-grant-software-webm");
    h.get_by_role_and_label(role, &label).scroll_to_me();
    h.step();
    assert!(
        !h.get_by_role_and_label(role, &label)
            .accesskit_node()
            .is_disabled()
    );
    crate::automation::grant_software_webm(
        &mut h.state_mut().as_mut().unwrap().app,
        output.clone(),
    );
    h.run_steps(3);
    let profile = ct_i18n::tr("automation-software-webm-profile");
    h.get_by_label(&profile).scroll_to_me();
    h.step();
    let _ = h.get_by_label(&profile);
    let view = h.state().as_ref().unwrap().app.automation.view();
    assert_eq!(view.export_profile, Some(ExportGrantProfile::SoftwareWebm));
    let display = view.export_destination.unwrap();
    assert!(!output.exists());
    crate::automation::grant_software_webm(
        &mut h.state_mut().as_mut().unwrap().app,
        occupied.clone(),
    );
    h.run_steps(2);
    let view = h.state().as_ref().unwrap().app.automation.view();
    assert_eq!(view.export_profile, Some(ExportGrantProfile::SoftwareWebm));
    assert_eq!(view.export_destination.as_deref(), Some(display.as_str()));
    assert!(view.error.is_some());
    assert_eq!(std::fs::read(occupied).unwrap(), b"old WebM remains");
    let f = h.state_mut().take().unwrap();
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.settings, settings);
    assert_eq!(
        (
            f.app.doc.editor.revision(),
            f.app.doc.editor.undo_id(),
            f.app.doc.editor.redo_id(),
            f.app.doc.is_dirty()
        ),
        history
    );
    f.close();
}
