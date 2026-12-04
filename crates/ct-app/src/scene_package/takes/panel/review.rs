use super::{fields, session, text, *};
use ct_i18n::tr;
use egui::{Button, ScrollArea, Ui};

pub(crate) fn show_review(ui: &mut Ui, review: &OutgoingReview, form: &mut ExportForm) -> Actions {
    let mut actions = Actions::default();
    ui.heading(tr("take-session-outgoing"));
    ui.label(tr("take-session-inventory-note"));
    // These controls stay above all take inventories, declarations and long text.
    ui.horizontal_wrapped(|ui| {
        if ui.button(tr("take-session-review")).clicked() {
            actions.commands.push(Action::Review);
        }
        if ui.button(tr("scene-package-choose-output")).clicked() {
            actions.commands.push(Action::ChooseDestination);
        }
        let can_confirm = review.can_confirm
            && review.declaration_error.is_none()
            && !review.takes.is_empty()
            && form.reviewed
            && form.destination.is_some()
            && fields::license_valid(form);
        if ui
            .add_enabled(can_confirm, Button::new(tr("take-session-confirm")))
            .clicked()
        {
            actions.commands.push(Action::Confirm);
        }
        if ui.button(tr("batch-close")).clicked() {
            actions.commands.push(Action::CloseReview);
        }
    });
    if let Some(destination) = &form.destination {
        text::literal(ui, &mut actions, &destination.display().to_string(), false);
    }
    // Above the scroll area, so the reason Confirm waits stays in view.
    if let Some(error) = &review.declaration_error {
        ui.colored_label(ui.visuals().error_fg_color, error);
    }
    if let Some(warning) = &review.warning {
        text::literal(ui, &mut actions, warning, true);
    }
    let height =
        (ui.ctx().content_rect().bottom() - ui.next_widget_position().y - 45.0).clamp(80.0, 680.0);
    let mut changed = false;
    ScrollArea::vertical()
        .id_salt(("take_session_outgoing", review.id))
        .auto_shrink([false, false])
        .min_scrolled_height(height)
        .max_height(height)
        .show(ui, |ui| {
            text::field(
                ui,
                &mut actions,
                "take-session-package-id",
                &review.based_on_package,
            );
            text::field(
                ui,
                &mut actions,
                "take-session-project-ref",
                &review.project_ref,
            );
            text::field(
                ui,
                &mut actions,
                "take-session-guide-revision",
                &review.revision,
            );
            ui.label(tr("take-session-mixed-formats"));
            if review.takes.is_empty() {
                ui.label(tr("take-session-no-takes"));
            }
            for item in &review.takes {
                ui.push_id(&item.take.id, |ui| {
                    ui.group(|ui| {
                        if ui
                            .add_enabled(item.can_preview, Button::new(tr("take-session-preview")))
                            .clicked()
                        {
                            actions.commands.push(Action::PreviewTake {
                                id: item.take.id.clone(),
                            });
                        }
                        session::take_details(ui, &item.take, &mut actions);
                        ui.label(ct_i18n::tr!(
                            "take-session-version",
                            version = item.version.to_string()
                        ));
                        ui.label(tr(match item.reuse {
                            Reuse::Stored => "take-session-reused",
                            Reuse::NewlyRendered => "take-session-new-render",
                        }));
                        ui.label(ct_i18n::tr!(
                            "take-session-media-size",
                            ticks = item.duration_flicks.to_string(),
                            bytes = item.bytes.to_string()
                        ));
                        if !item.synthetic_reasons.is_empty() {
                            ui.label(ct_i18n::tr!(
                                "export-marking-found",
                                reasons = item.synthetic_reasons.join(", ")
                            ));
                        }
                        text::field(ui, &mut actions, "take-session-media-hash", &item.sha256);
                        text::field(
                            ui,
                            &mut actions,
                            "take-session-content-hash",
                            &item.content_hash,
                        );
                        ui.collapsing(tr("take-session-files"), |ui| {
                            for file in &item.files {
                                text::literal(ui, &mut actions, &file.path, false);
                                ui.label(ct_i18n::tr!(
                                    "take-session-file-bytes",
                                    bytes = file.bytes.to_string()
                                ));
                                text::literal(ui, &mut actions, &file.sha256, false);
                            }
                        });
                    });
                });
            }
            ui.separator();
            let unmarked = review
                .takes
                .iter()
                .filter(|item| item.synthetic_reasons.is_empty())
                .count();
            if unmarked > 0 && unmarked < review.takes.len() {
                ui.label(tr("take-session-unmarked-only"));
            }
            changed = fields::show(ui, form, &mut actions, unmarked > 0);
            ui.checkbox(&mut form.reviewed, tr("take-session-reviewed"));
        });
    if changed {
        form.reviewed = false;
        actions.form_changed = true;
        // A field and Confirm may be invoked in one input frame. Never return a
        // publication request for declarations that were changed in that frame.
        actions
            .commands
            .retain(|action| !matches!(action, Action::Confirm));
    }
    actions
}
