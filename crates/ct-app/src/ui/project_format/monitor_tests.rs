//! Actual button behavior remains a draft; no native display query is needed.
use super::*;
use egui_kittest::kittest::NodeT;
use egui_kittest::{Harness, kittest::Queryable};

#[test]
fn screen_resolution_button_copies_exact_size_without_changing_frame_rate() {
    for size in [[3440, 1440], [1440, 2560], [16_384, 8_192]] {
        let initial = FormatDraft {
            canvas: [1920, 1080],
            frame_rate: FrameRate::FPS_59_94,
        };
        let mut harness = Harness::builder().build_ui_state(
            move |ui, draft: &mut FormatDraft| monitor_button(ui, draft, Some(size)),
            initial,
        );
        harness.run_steps(3);
        let label = tr("project-format-use-monitor");
        let button = harness.get_by_role_and_label(egui::accesskit::Role::Button, &label);
        assert!(!button.accesskit_node().is_disabled());
        assert_eq!(harness.state(), &initial);
        button.click();
        harness.run_steps(2);
        assert_eq!(
            harness.state().canvas,
            size,
            "never silently clamp a display size"
        );
        assert_eq!(harness.state().frame_rate, initial.frame_rate);
        if size[0] > MAX_DIMENSION {
            assert_eq!(
                harness.state().validate(),
                Err(crate::project_format::FormatError::Canvas)
            );
        } else {
            assert!(harness.state().validate().is_ok());
        }
    }
}

#[test]
fn missing_monitor_disables_the_button_without_fabricating_a_resolution() {
    let initial = FormatDraft {
        canvas: [2560, 1440],
        frame_rate: FrameRate::FPS_30,
    };
    let mut harness = Harness::builder().build_ui_state(
        |ui, draft: &mut FormatDraft| monitor_button(ui, draft, None),
        initial,
    );
    harness.run_steps(3);
    let label = tr("project-format-use-monitor");
    let button = harness.get_by_role_and_label(egui::accesskit::Role::Button, &label);
    assert!(button.accesskit_node().is_disabled());
    button.click();
    harness.run_steps(2);
    assert_eq!(harness.state(), &initial);
}
