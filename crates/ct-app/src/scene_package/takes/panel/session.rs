use super::{text, *};
use ct_i18n::tr;
use egui::{Button, ScrollArea, Ui};

pub(crate) fn show_session(ui: &mut Ui, view: &ViewModel) -> Actions {
    let mut actions = Actions::default();
    let idle = matches!(view.modal, ModalView::None);
    let selected = view.session.as_ref().and_then(|s| {
        s.takes
            .iter()
            .find(|t| Some(&t.id) == view.selected_take.as_ref())
    });
    ui.label(tr("take-session-note"));
    ui.add_enabled_ui(idle, |ui| {
        ui.horizontal_wrapped(|ui| {
            button(
                ui,
                view.permissions.create_session,
                "take-session-create",
                Action::CreateSession,
                &mut actions,
            );
            button(
                ui,
                view.permissions.open_session,
                "take-session-open",
                Action::OpenSession,
                &mut actions,
            );
            button(
                ui,
                view.session.is_some() && view.guide.is_some() && view.permissions.update_guide,
                "take-session-update-guide",
                Action::UpdateGuide,
                &mut actions,
            );
            button(
                ui,
                view.session.is_some() && view.permissions.prepare,
                "take-session-prepare",
                Action::Prepare,
                &mut actions,
            );
            button(
                ui,
                view.permissions.review,
                "take-session-review",
                Action::Review,
                &mut actions,
            );
            button(ui, true, "batch-close", Action::CloseWindow, &mut actions);
        });
        let shot = view.guide.as_ref().and_then(|g| {
            g.shots
                .iter()
                .find(|s| Some(&s.id) == g.selected_shot.as_ref())
        });
        ui.horizontal_wrapped(|ui| {
            button(
                ui,
                view.session.is_some() && shot.is_some() && view.permissions.new_workspace,
                "take-session-new-workspace",
                Action::NewTakeWorkspace {
                    shot_id: shot.map_or_else(String::new, |s| s.id.clone()),
                },
                &mut actions,
            );
            button(
                ui,
                view.workspace.is_some() && view.permissions.record_setup,
                "take-session-record-setup",
                Action::RecordSetup,
                &mut actions,
            );
        });
        if let Some(take) = selected {
            ui.horizontal_wrapped(|ui| {
                button(
                    ui,
                    take.can_open,
                    "take-session-open-take",
                    Action::OpenTake {
                        id: take.id.clone(),
                    },
                    &mut actions,
                );
                if take.state == TakeState::RecoveryRequired {
                    button(
                        ui,
                        take.can_recover,
                        "take-session-recover-take",
                        Action::RecoverTake {
                            id: take.id.clone(),
                        },
                        &mut actions,
                    );
                    button(
                        ui,
                        take.can_confirm_recovery,
                        "take-session-confirm-recovery",
                        Action::ConfirmRecovery {
                            id: take.id.clone(),
                        },
                        &mut actions,
                    );
                }
                match take.state {
                    TakeState::Kept => button(
                        ui,
                        take.can_change_state,
                        "take-session-discard",
                        Action::SetKept {
                            id: take.id.clone(),
                            kept: false,
                        },
                        &mut actions,
                    ),
                    TakeState::Discarded => button(
                        ui,
                        take.can_change_state,
                        "take-session-restore",
                        Action::SetKept {
                            id: take.id.clone(),
                            kept: true,
                        },
                        &mut actions,
                    ),
                    _ => {}
                }
                let mut preferred = take.preferred;
                if ui
                    .add_enabled(
                        take.state == TakeState::Kept && take.can_change_state,
                        egui::Checkbox::new(&mut preferred, tr("take-session-preferred")),
                    )
                    .changed()
                {
                    actions.commands.push(Action::SetPreferred {
                        id: take.id.clone(),
                        preferred,
                    });
                }
                button(
                    ui,
                    take.state == TakeState::Kept && take.can_rerender,
                    "take-session-rerender",
                    Action::RerenderTake {
                        id: take.id.clone(),
                    },
                    &mut actions,
                );
            });
            if take.state == TakeState::RecoveryRequired {
                ui.label(tr("take-session-recovery-note"));
            }
        }
    });
    if let Some(status) = &view.status {
        text::literal(ui, &mut actions, status, true);
    }
    let height = ui.available_height().max(80.0);
    ScrollArea::vertical()
        .id_salt("take_session_content")
        .auto_shrink([false, false])
        .max_height(height)
        .show(ui, |ui| {
            if let Some(session) = &view.session {
                text::field(
                    ui,
                    &mut actions,
                    "take-session-folder",
                    &session.folder.display().to_string(),
                );
                text::field(ui, &mut actions, "take-session-identity", &session.id);
            } else {
                ui.label(tr("take-session-no-session"));
            }
            if let Some(guide) = &view.guide {
                super::guide::show(ui, guide, idle && view.permissions.select, &mut actions);
            } else {
                ui.label(tr("take-session-no-guide"));
            }
            if let Some(workspace) = &view.workspace {
                ui.group(|ui| {
                    ui.strong(tr("take-session-workspace"));
                    text::field(ui, &mut actions, "take-session-shot-id", &workspace.shot_id);
                    text::field(
                        ui,
                        &mut actions,
                        "take-session-shot-revision",
                        &workspace.shot_revision,
                    );
                    text::format(ui, &workspace.format);
                    ui.label(tr("take-session-record-note"));
                });
            }
            if let Some(session) = &view.session {
                ui.separator();
                ui.strong(tr("take-session-takes"));
                if session.takes.is_empty() {
                    ui.label(tr("take-session-no-takes"));
                }
                ScrollArea::vertical()
                    .id_salt("take_session_take_rows")
                    .max_height(175.0)
                    .show_rows(
                        ui,
                        ui.spacing().interact_size.y,
                        session.takes.len(),
                        |ui, range| {
                            for index in range {
                                let take = &session.takes[index];
                                text::seen(&mut actions, &take.id);
                                text::seen(&mut actions, &take.shot_id);
                                let label = ct_i18n::tr!(
                                    "take-session-row",
                                    number = take.number.to_string(),
                                    shot = text::display(&take.shot_id, false),
                                    id = text::display(&take.id, false)
                                );
                                let current = Some(&take.id) == view.selected_take.as_ref();
                                ui.push_id(&take.id, |ui| {
                                    if ui
                                        .add_enabled(
                                            idle && view.permissions.select,
                                            Button::selectable(current, label).truncate(),
                                        )
                                        .clicked()
                                        && !current
                                    {
                                        actions.commands.push(Action::SelectTake(take.id.clone()));
                                    }
                                });
                            }
                        },
                    );
                if let Some(take) = selected {
                    take_details(ui, take, &mut actions);
                }
            }
        });
    actions
}
fn button(ui: &mut Ui, enabled: bool, key: &str, action: Action, actions: &mut Actions) {
    if ui.add_enabled(enabled, Button::new(tr(key))).clicked() {
        actions.commands.push(action);
    }
}
pub(super) fn take_details(ui: &mut Ui, take: &TakeView, actions: &mut Actions) {
    text::field(ui, actions, "take-session-take-id", &take.id);
    text::field(ui, actions, "take-session-shot-id", &take.shot_id);
    text::field(
        ui,
        actions,
        "take-session-captured-revision",
        &take.shot_revision,
    );
    ui.label(ct_i18n::tr!(
        "take-session-number",
        number = take.number.to_string()
    ));
    ui.label(tr(match take.state {
        TakeState::Kept => "take-session-kept",
        TakeState::Discarded => "take-session-discarded",
        TakeState::Finalizing => "take-session-finalizing",
        TakeState::RecoveryRequired => "take-session-recovery",
    }));
    if take.preferred {
        ui.label(tr("take-session-preferred"));
    }
    match take.binding {
        BindingState::Current => {}
        BindingState::Revised => {
            ui.label(tr("take-session-revised-binding"));
        }
        BindingState::Removed => {
            ui.label(tr("take-session-removed-binding"));
        }
    }
    if let Some(at) = &take.recorded_at {
        text::field(ui, actions, "take-session-recorded-at", at);
    } else {
        ui.label(tr("take-session-no-recorded-at"));
    }
    text::format(ui, &take.format);
}
