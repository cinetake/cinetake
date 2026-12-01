//! Actual Starting dispatcher controls, with an owned blocked error-only starter.

use super::*;
use egui_kittest::kittest::Queryable;

#[path = "controls_fixture.rs"]
mod controls_fixture;
use controls_fixture::{app, with_held_startup};

#[test]
fn cancel_during_startup_keeps_the_session_until_the_starter_returns() {
    with_held_startup(|h| {
        h.get_by_role_and_label(egui::accesskit::Role::Button, &tr("dialog-cancel"))
            .click();
        h.run_steps(2);
        assert!(matches!(
            app(h).recording.as_ref().map(|session| &session.phase),
            Some(Phase::Starting(_))
        ));
        // This is the actual job.cancelling-driven panel, not a supplied test flag.
        h.get_by_role_and_label(
            egui::accesskit::Role::Label,
            &tr("recorder-start-canceling"),
        );
        assert!(h.query_by_label(&tr("dialog-cancel")).is_none());
        assert!(h.query_by_label(&tr("recorder-start-retry")).is_none());
        assert!(app(h).state.notice.is_none());
        h.run_steps(3);
        assert!(
            app(h).recording.is_some(),
            "Cancel must wait for owned startup work"
        );
        h.get_by_role_and_label(
            egui::accesskit::Role::Label,
            &tr("recorder-start-canceling"),
        );
    });
}

#[test]
fn close_during_startup_cancels_and_waits_for_owned_cleanup() {
    with_held_startup(|h| {
        h.input_mut()
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .events
            .push(egui::ViewportEvent::Close);
        h.run_steps(1);
        let commands = &h.output().viewport_output[&egui::ViewportId::ROOT].commands;
        assert!(commands.contains(&ViewportCommand::CancelClose));
        assert!(!commands.contains(&ViewportCommand::Close));
        assert!(!commands.contains(&ViewportCommand::Focus));
        assert!(matches!(
            app(h).recording.as_ref().map(|session| &session.phase),
            Some(Phase::Starting(_))
        ));
        h.get_by_role_and_label(
            egui::accesskit::Role::Label,
            &tr("recorder-start-canceling"),
        );
        assert!(h.query_by_label(&tr("dialog-cancel")).is_none());
        assert!(app(h).state.notice.is_none());
        h.input_mut()
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .events
            .clear();
        h.run_steps(3);
        assert!(app(h).recording.is_some());
        h.get_by_role_and_label(
            egui::accesskit::Role::Label,
            &tr("recorder-start-canceling"),
        );
    });
}
