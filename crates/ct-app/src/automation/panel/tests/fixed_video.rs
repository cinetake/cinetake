//! Exercise the real export menu and grant dispatch with an owned picker result.
use crate::{
    automation::{app_tests::Fixture, protocol::ExportGrantProfile},
    export_presets::Format,
};
use egui::accesskit::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

#[test]
fn actual_fixed_video_menu_selects_exact_host_grants() {
    if crate::isolated_ui_test::run() {
        return;
    }
    ct_i18n::set_language(ct_i18n::Language::English);
    let mut fixture = Fixture::new();
    fixture.app.automation.panel.open = true;
    let project = fixture.app.root_project().clone();
    let settings = fixture.app.settings.clone();
    let directory = fixture.path("unused.mp4").parent().unwrap().to_owned();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1280.0, 1500.0))
        .build_ui_state(
            move |ui, state: &mut Option<(Fixture, Vec<Format>)>| {
                let (fixture, picker_calls) = state.as_mut().unwrap();
                super::show_window_with_fixed_video_picker(
                    &mut fixture.app,
                    ui.ctx(),
                    |format, _| {
                        picker_calls.push(format);
                        Some(directory.join(format!("{}.{}", format.id(), format.extension())))
                    },
                );
            },
            Some((fixture, Vec::new())),
        );
    let menu = ct_i18n::tr("automation-grant-fixed-video");
    let mut expected_calls = Vec::new();
    for (format, profile, file) in [
        (
            Format::Mp4Hevc,
            ExportGrantProfile::SoftwareHevc,
            "hevc.mp4",
        ),
        (Format::Mp4Av1, ExportGrantProfile::SoftwareAv1, "av1.mp4"),
        (
            Format::MovProRes,
            ExportGrantProfile::SoftwareProres,
            "prores.mov",
        ),
    ] {
        h.get_by_role_and_label(Role::Button, &menu).scroll_to_me();
        h.run_steps(3);
        h.get_by_role_and_label(Role::Button, &menu)
            .click_accesskit();
        h.run_steps(3);
        assert_eq!(h.state().as_ref().unwrap().1, expected_calls);
        let format_label = ct_i18n::tr(format.label_id());
        h.get_by_role_and_label(Role::Button, &format_label)
            .click_accesskit();
        h.run_steps(3);
        expected_calls.push(format);
        let (fixture, picker_calls) = h.state().as_ref().unwrap();
        assert_eq!(picker_calls, &expected_calls);
        let view = fixture.app.automation.view();
        assert_eq!(view.export_profile, Some(profile), "{:?}", view.error);
        assert!(view.export_destination.unwrap().ends_with(file));
        assert!(!fixture.path(file).exists(), "approval must not export");
        let profile_label = ct_i18n::tr!("automation-fixed-video-profile", format = format_label);
        h.get_by_label(&profile_label).scroll_to_me();
        h.run_steps(3);
        h.get_by_label(&profile_label);
    }

    let disable = ct_i18n::tr("automation-disable");
    h.get_by_role_and_label(Role::Button, &disable)
        .scroll_to_me();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, &disable)
        .click_accesskit();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, &menu).scroll_to_me();
    h.run_steps(3);
    assert!(
        h.get_by_role_and_label(Role::Button, &menu)
            .accesskit_node()
            .is_disabled()
    );
    let (fixture, picker_calls) = h.state_mut().take().unwrap();
    assert_eq!(picker_calls, expected_calls);
    assert!(fixture.app.automation.view().export_profile.is_none());
    assert_eq!(fixture.app.root_project(), &project);
    assert_eq!(fixture.app.settings, settings);
    fixture.close();
}
