//! Real batch failures must not displace the recovery dialog's actions.
use super::*;
use egui_kittest::{Harness, kittest::Queryable};

#[test]
fn many_real_dismissal_errors_leave_the_footer_visible_and_clickable() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for size in [egui::vec2(900.0, 700.0), egui::vec2(800.0, 520.0)] {
        let directory = tempfile::tempdir().unwrap();
        let registry = Registry::new(directory.path().join("registry"));
        for index in 0..24 {
            drop(
                registry
                    .begin(&directory.path().join(format!(
                        "generated-recording-with-a-readable-long-name-{index:02}.mkv"
                    )))
                    .unwrap(),
            );
        }
        let ctx = egui::Context::default();
        let mut state = State::new(registry.clone());
        state.discover(&ctx);
        assert!(wait(&mut state).is_none());
        assert_eq!(state.candidates.len(), 24);
        // Another owner claims the offered sessions after discovery. The real
        // Dismiss all worker must return one failure per still-active lease.
        let active: Vec<_> = state
            .candidates
            .iter()
            .map(|candidate| registry.claim(&candidate.id).unwrap())
            .collect();
        let mut harness = Harness::builder()
            .with_size(size)
            .build_ui_state(|ui, state: &mut State| state.show(ui.ctx(), true), state);
        harness.run_steps(3);
        let dismiss_all = ct_i18n::tr("recording-recovery-dismiss-all");
        let later = ct_i18n::tr("recording-recovery-later");
        for label in [&dismiss_all, &later] {
            let bounds = harness
                .get_by_role_and_label(egui::accesskit::Role::Button, label)
                .rect();
            assert!(harness.ctx.viewport_rect().contains_rect(bounds));
        }
        harness.get_by_label(&dismiss_all).click();
        harness.run_steps(2);
        assert!(wait(harness.state_mut()).is_none());
        assert_eq!(harness.state().candidates.len(), 24);
        let Some((WorkKind::Dismiss, error)) = &harness.state().error else {
            panic!("all claimed sessions must report real dismissal errors")
        };
        assert_eq!(error.lines().count(), 24);
        harness.run_steps(4);
        for label in [&dismiss_all, &later] {
            let bounds = harness
                .get_by_role_and_label(egui::accesskit::Role::Button, label)
                .rect();
            assert!(
                harness.ctx.viewport_rect().contains_rect(bounds),
                "batch errors displaced {label}: {bounds:?} in {size:?}"
            );
        }
        // A geometry assertion alone is insufficient: invoke the actual button
        // and prove it dismisses only the modal, preserving every failed offer.
        harness.get_by_label(&later).click();
        harness.run_steps(2);
        assert!(!harness.state().is_open());
        assert!(harness.state().error.is_none());
        drop(active);
        assert_eq!(registry.discover().unwrap().len(), 24);
    }
}
