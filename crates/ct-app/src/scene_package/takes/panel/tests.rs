//! Actual widgets with passive generated projections: no app/device/file creation.
use super::*;
use egui::accesskit::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

struct State {
    view: ViewModel,
    form: ExportForm,
    commands: Vec<Action>,
    changed: usize,
    needs_cjk: bool,
}
fn format() -> Format {
    Format {
        width: 160,
        height: 90,
        fps_num: 30,
        fps_den: 1,
        sample_rate: 48000,
    }
}
fn take() -> TakeView {
    TakeView {
        id: "take_A".into(),
        shot_id: "shot_1".into(),
        shot_revision: "s1-a".into(),
        number: 1,
        recorded_at: Some("2026-11-11T10:11:12Z".into()),
        format: format(),
        state: TakeState::Kept,
        binding: BindingState::Revised,
        preferred: false,
        can_open: true,
        can_change_state: true,
        can_rerender: true,
        can_recover: false,
        can_confirm_recovery: false,
    }
}
fn state() -> State {
    State {
        view: ViewModel {
            session: Some(SessionView {
                id: "session_owned".into(),
                folder: "owned-session".into(),
                takes: vec![take()],
            }),
            guide: Some(GuideView {
                package_id: "package_new".into(),
                project_ref: "project_owned".into(),
                revision: "41".into(),
                format: format(),
                shots: vec![ShotView {
                    id: "shot_1".into(),
                    revision: "s1-b".into(),
                    title: "<b>出口</b>".into(),
                    scene: None,
                    instruction:
                        "Literal [link](https://invalid.example)\r\nKeep every word.\u{202e}".into(),
                    narration: Some("Read the exact text.".into()),
                    target_flicks: Some(705_600_000),
                }],
                selected_shot: Some("shot_1".into()),
            }),
            workspace: Some(WorkspaceView {
                shot_id: "shot_1".into(),
                shot_revision: "s1-b".into(),
                format: format(),
            }),
            selected_take: Some("take_A".into()),
            permissions: Permissions {
                create_session: true,
                open_session: true,
                select: true,
                new_workspace: true,
                record_setup: true,
                update_guide: true,
                prepare: true,
                review: true,
            },
            status: None,
            modal: ModalView::None,
        },
        form: ExportForm::default(),
        commands: vec![],
        changed: 0,
        needs_cjk: false,
    }
}
fn click(h: &mut Harness<'_, State>, key: &str) {
    let label = ct_i18n::tr(key);
    let node = h.get_by_role_and_label(Role::Button, &label);
    assert!(!node.accesskit_node().is_disabled(), "{key}");
    node.click();
    h.run_steps(2);
}
#[test]
fn actual_take_session_controls_return_explicit_noop_aware_actions_and_review() {
    ct_i18n::set_language(ct_i18n::Language::English);
    let mut h = Harness::builder()
        .with_size(egui::vec2(1050.0, 950.0))
        .build_ui_state(
            |ui, state: &mut State| {
                let out = show(ui.ctx(), &state.view, &mut state.form);
                state.commands.extend(out.commands);
                state.changed += usize::from(out.form_changed);
                state.needs_cjk |= out.needs_cjk;
            },
            state(),
        );
    h.run_steps(3);
    assert!(h.state().commands.is_empty());
    assert!(h.state().needs_cjk);
    assert_eq!(h.state().form.provenance, Provenance::Unknown);
    assert!(!h.state().form.reviewed);
    click(&mut h, "take-session-new-workspace");
    assert_eq!(
        h.state_mut().commands.pop(),
        Some(Action::NewTakeWorkspace {
            shot_id: "shot_1".into()
        })
    );
    click(&mut h, "take-session-record-setup");
    assert_eq!(h.state_mut().commands.pop(), Some(Action::RecordSetup));
    click(&mut h, "take-session-open-take");
    assert_eq!(
        h.state_mut().commands.pop(),
        Some(Action::OpenTake {
            id: "take_A".into()
        })
    );
    let preferred = ct_i18n::tr("take-session-preferred");
    h.get_by_role_and_label(Role::CheckBox, &preferred).click();
    h.run_steps(2);
    assert_eq!(
        h.state_mut().commands.pop(),
        Some(Action::SetPreferred {
            id: "take_A".into(),
            preferred: true
        })
    );
    assert!(
        !h.state().view.session.as_ref().unwrap().takes[0].preferred,
        "panel never edits the ledger projection"
    );
    click(&mut h, "take-session-discard");
    assert_eq!(
        h.state_mut().commands.pop(),
        Some(Action::SetKept {
            id: "take_A".into(),
            kept: false
        })
    );
    assert_eq!(
        h.state().view.session.as_ref().unwrap().takes[0].state,
        TakeState::Kept
    );
    h.state_mut().view.session.as_mut().unwrap().takes[0].state = TakeState::Discarded;
    h.run_steps(2);
    click(&mut h, "take-session-restore");
    assert_eq!(
        h.state_mut().commands.pop(),
        Some(Action::SetKept {
            id: "take_A".into(),
            kept: true
        })
    );
    h.state_mut().view.modal = ModalView::Busy {
        stage: JobStage::Preparing,
        progress: Some(Progress { done: 1, total: 2 }),
        cancellable: true,
    };
    h.run_steps(2);
    click(&mut h, "dialog-cancel");
    assert_eq!(h.state_mut().commands.pop(), Some(Action::Cancel));
    assert!(
        matches!(h.state().view.modal, ModalView::Busy { .. }),
        "cancel is a controller request, not a fake completed job"
    );
    h.state_mut().view.modal = ModalView::Review(OutgoingReview {
        id: 3,
        based_on_package: "package_new".into(),
        project_ref: "project_owned".into(),
        revision: "41".into(),
        takes: vec![OutgoingTake {
            synthetic_reasons: Vec::new(),
            take: take(),
            version: 1,
            duration_flicks: 705_600_000,
            bytes: 1234,
            sha256: "ab".repeat(32),
            content_hash: "cd".repeat(32),
            reuse: Reuse::Stored,
            files: vec![InventoryFile {
                path: "media/take_A.mp4".into(),
                bytes: 1234,
                sha256: "ab".repeat(32),
            }],
            can_preview: true,
        }],
        can_confirm: true,
        warning: None,
        declaration_error: None,
    });
    h.state_mut().form.destination = Some("owned-output.scenepkg".into());
    h.run_steps(3);
    let confirm = ct_i18n::tr("take-session-confirm");
    assert!(
        h.get_by_role_and_label(Role::Button, &confirm)
            .accesskit_node()
            .is_disabled()
    );
    let reviewed = ct_i18n::tr("take-session-reviewed");
    h.get_by_role_and_label(Role::CheckBox, &reviewed)
        .scroll_to_me();
    h.run_steps(3);
    h.get_by_role_and_label(Role::CheckBox, &reviewed).click();
    h.run_steps(2);
    assert!(h.state().form.reviewed);
    click(&mut h, "take-session-confirm");
    assert_eq!(h.state_mut().commands.pop(), Some(Action::Confirm));
    assert_eq!(
        h.state().changed,
        0,
        "review acknowledgement alone does not invalidate its candidate"
    );
    let missing = ct_i18n::tr("take-session-declarer-required");
    if let ModalView::Review(review) = &mut h.state_mut().view.modal {
        review.declaration_error = Some(missing.clone());
    }
    h.run_steps(3);
    assert!(
        h.get_by_role_and_label(Role::Button, &confirm)
            .accesskit_node()
            .is_disabled(),
        "refused declarations keep Confirm disabled even after acknowledgement"
    );
    h.get_by_label(&missing);
    // The session panel behind the review has a disabled button of this name.
    let review = ct_i18n::tr("take-session-review");
    h.get_all_by_role_and_label(Role::Button, &review)
        .find(|n| !n.accesskit_node().is_disabled())
        .expect("the review's own package check stays enabled")
        .click();
    h.run_steps(2);
    assert_eq!(
        h.state_mut().commands.pop(),
        Some(Action::Review),
        "the package review stays available to re-check corrected declarations"
    );
    if let ModalView::Review(review) = &mut h.state_mut().view.modal {
        review.declaration_error = None;
    }
    h.run_steps(2);
    assert_eq!(
        h.state().view.guide.as_ref().unwrap().shots[0].instruction,
        "Literal [link](https://invalid.example)\r\nKeep every word.\u{202e}"
    );
}

#[test]
fn interrupted_take_recovery_and_checkpoint_confirmation_are_distinct_actions() {
    ct_i18n::set_language(ct_i18n::Language::English);
    let mut view = state();
    let take = &mut view.view.session.as_mut().unwrap().takes[0];
    take.state = TakeState::RecoveryRequired;
    take.can_recover = true;
    let mut h = Harness::builder()
        .with_size(egui::vec2(1050.0, 950.0))
        .build_ui_state(
            |ui, state: &mut State| {
                state
                    .commands
                    .extend(show(ui.ctx(), &state.view, &mut state.form).commands);
            },
            view,
        );
    h.run_steps(3);
    assert!(h.state().commands.is_empty());
    assert!(
        h.get_by_role_and_label(Role::Button, &ct_i18n::tr("take-session-confirm-recovery"))
            .accesskit_node()
            .is_disabled()
    );
    click(&mut h, "take-session-recover-take");
    assert_eq!(
        h.state_mut().commands.pop(),
        Some(Action::RecoverTake {
            id: "take_A".into()
        })
    );
    let take = &mut h.state_mut().view.session.as_mut().unwrap().takes[0];
    take.can_recover = false;
    take.can_confirm_recovery = true;
    h.run_steps(2);
    click(&mut h, "take-session-confirm-recovery");
    assert_eq!(
        h.state_mut().commands.pop(),
        Some(Action::ConfirmRecovery {
            id: "take_A".into()
        })
    );
    assert_eq!(
        h.state().view.session.as_ref().unwrap().takes[0].state,
        TakeState::RecoveryRequired,
        "passive widgets cannot mark a take complete"
    );
}
