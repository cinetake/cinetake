//! Modal questions (unsaved changes, recovery) and transient notices.

use crate::ui::direction::ShowMirrored as _;
use std::time::Duration;

use ct_i18n::tr;
use egui::{Align2, Color32, Context, Id, Modal, RichText};

use crate::app::{EditorApp, Pending};
use crate::theme::{Palette, brand};

/// How long notices stay visible.
const NOTICE_DURATION: Duration = Duration::from_secs(4);

pub fn show(ctx: &Context, app: &mut EditorApp) {
    unsaved_prompt(ctx, app);
    recovery_prompt(ctx, app);
    notice(ctx, app);
}

fn unsaved_prompt(ctx: &Context, app: &mut EditorApp) {
    if app.state.pending.is_none() {
        return;
    }
    let mut answer: Option<Option<bool>> = None; // Some(Some(save?)) or Some(None) = cancel
    // A narration that is still being placed would be left out of what is saved.
    let placing = app.is_placing_narration() || app.is_placing_recording();
    if !placing && !app.doc.is_dirty() {
        let pending = app.state.pending.take().expect("pending document action");
        app.perform(pending);
        return;
    }
    if placing {
        ctx.request_repaint();
    }
    let modal = Modal::new(Id::new("unsaved_prompt")).show_mirrored(ctx, |ui| {
        ui.set_width(420.0);
        ui.heading(tr("dialog-unsaved-title"));
        ui.add_space(6.0);
        ui.label(ct_i18n::tr!("dialog-unsaved-body", name = app.doc.name()));
        ui.add_space(12.0);
        ui.with_layout(crate::ui::direction::trailing(ui), |ui| {
            let save =
                egui::Button::new(RichText::new(tr("dialog-save")).color(brand::ACCENT_TEXT))
                    .fill(brand::ACCENT);
            if ui.add_enabled(!placing, save).clicked() {
                answer = Some(Some(true));
            }
            if ui
                .add_enabled(!placing, egui::Button::new(tr("dialog-dont-save")))
                .clicked()
            {
                answer = Some(Some(false));
            }
            if ui.button(tr("dialog-cancel")).clicked() {
                answer = Some(None);
            }
        });
    });
    if modal.should_close() && answer.is_none() {
        answer = Some(None);
    }
    if let Some(choice) = answer {
        let pending = app.state.pending.take().expect("pending document action");
        if let Some(save) = choice
            && (!save || app.save())
        {
            app.perform(pending);
        }
    }
    // Keep the quit request visible to the user even if the window was asked to close.
    if matches!(app.state.pending, Some(Pending::Quit)) {
        ctx.request_repaint();
    }
}

fn recovery_prompt(ctx: &Context, app: &mut EditorApp) {
    let Some(path) = app.state.recovery.first().cloned() else {
        app.state.recovery_offer = None;
        return;
    };
    if !app.can_offer_recovery() {
        return;
    }
    if app
        .state
        .recovery_offer
        .as_ref()
        .is_none_or(|(shown, _)| shown != &path)
    {
        match crate::document::Document::recovery_offer(&path) {
            Ok(Some(file)) => app.state.recovery_offer = Some((path.clone(), file)),
            Ok(None) => {
                app.state.recovery.remove(0);
                app.state.recovery_offer = None;
                ctx.request_repaint();
                return;
            }
            Err(error) => {
                app.state.recovery.remove(0);
                app.state.recovery_offer = None;
                app.notify(
                    ct_i18n::tr!("error-open-project", error = error.to_string()),
                    true,
                );
                return;
            }
        }
    }
    let mut recover = None;
    Modal::new(Id::new("recovery_prompt")).show_mirrored(ctx, |ui| {
        ui.set_width(440.0);
        ui.heading(tr("recover-title"));
        ui.add_space(6.0);
        ui.label(ct_i18n::tr!("recover-body", app = ct_brand::APP_NAME));
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        ui.label(RichText::new(name).small().weak());
        ui.add_space(12.0);
        ui.with_layout(crate::ui::direction::trailing(ui), |ui| {
            let ok = egui::Button::new(RichText::new(tr("recover-open")).color(brand::ACCENT_TEXT))
                .fill(brand::ACCENT);
            if ui.add(ok).clicked() {
                recover = Some(true);
            }
            if ui.button(tr("recover-discard")).clicked() {
                recover = Some(false);
            }
        });
    });
    if let Some(recover) = recover {
        let (_, file) = app
            .state
            .recovery_offer
            .take()
            .expect("displayed recovery offer");
        app.state.recovery.remove(0);
        if recover {
            app.recover_offered(&path, Some(&file));
        } else if let Err(error) = crate::document::Document::discard_offered(&path, &file) {
            app.notify(
                ct_i18n::tr!("error-open-project", error = error.to_string()),
                true,
            );
        }
    }
}

fn notice(ctx: &Context, app: &mut EditorApp) {
    let Some(notice) = &app.state.notice else {
        return;
    };
    let age = notice.since.elapsed();
    if age > NOTICE_DURATION {
        app.state.notice = None;
        return;
    }
    ctx.request_repaint_after(NOTICE_DURATION - age);
    egui::Area::new(Id::new("notice"))
        .anchor(Align2::CENTER_BOTTOM, egui::vec2(0.0, -320.0))
        .order(egui::Order::Foreground)
        .interactable(false)
        .show(ctx, |ui| {
            notice_content(ui, &notice.text, notice.is_error);
        });
}

/// Shared notice content; lifetime and viewport placement belong to the caller.
pub fn notice_content(ui: &mut egui::Ui, text: &str, is_error: bool) -> egui::InnerResponse<()> {
    let palette = if ui.ctx().global_style().visuals.dark_mode {
        Palette::DARK
    } else {
        Palette::LIGHT
    };
    let accent = if is_error {
        brand::RECORD
    } else {
        brand::ACCENT
    };
    egui::Frame::new()
        .fill(palette.panel_raised)
        .stroke(egui::Stroke::new(1.0, accent))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(14, 8))
        .shadow(egui::Shadow {
            offset: [0, 4],
            blur: 16,
            spread: 0,
            color: Color32::from_black_alpha(80),
        })
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(palette.text));
        })
}
