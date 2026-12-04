//! Explicit stored-segment caption draft; all project mutations stay in the controller.
use crate::{EditorApp, ui::widgets::accessible_name};
use ct_i18n::tr;
use egui::{Button, Context, ScrollArea, TextEdit, Ui};

pub fn show_window(app: &mut EditorApp, ctx: &Context) {
    if !super::is_open(app) {
        return;
    }
    let mut opened = true;
    egui::Window::new(tr("transcript-caption-append-title"))
        .id(egui::Id::new("stored-transcript-caption-append"))
        .open(&mut opened)
        .default_size(egui::vec2(620.0, 520.0))
        .min_width(280.0)
        .min_height(180.0)
        .collapsible(false)
        .show(ctx, |ui| {
            crate::ui::direction::content(ui, |ui| contents(ui, app, ctx))
        });
    if !opened {
        super::close(app);
    }
}

fn contents(ui: &mut Ui, app: &mut EditorApp, ctx: &Context) {
    // The action row never scrolls out of view, even with64 long reviewed texts.
    let mut leave = false;
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(
                super::can_apply(app),
                Button::new(tr("transcript-caption-append-apply")),
            )
            .clicked()
        {
            super::apply(app, ctx);
            leave = !super::is_open(app);
        }
        if ui
            .add_enabled(
                super::preview_visible(app),
                Button::new(tr("transcript-caption-append-stop-preview")),
            )
            .clicked()
        {
            super::stop_preview(app);
        }
        if ui.button(tr("transcript-caption-append-close")).clicked() {
            super::close(app);
            leave = true;
        }
    });
    if leave {
        return;
    }
    if let Some(key) = super::error(app) {
        ui.label(tr(key));
    }
    let Some(rows) = super::rows(app) else {
        return;
    };
    // The controller admits at most64 rows; borrow only their plain draft data,
    // never a Project/Clip candidate. Setters recheck current draft authority.
    let rows: Vec<_> = rows
        .iter()
        .take(64)
        .enumerate()
        .map(|(index, row)| {
            (
                index,
                row.start,
                row.end,
                row.text.clone(),
                row.included,
                row.clipped_to_trim,
            )
        })
        .collect();
    let included = rows.iter().filter(|row| row.4).count();
    ui.label(ct_i18n::tr!(
        "transcript-caption-append-count",
        included = included.to_string(),
        total = rows.len().to_string()
    ));
    ui.separator();
    ScrollArea::vertical()
        .id_salt("stored-transcript-caption-append-rows")
        .max_height(ui.available_height().clamp(100.0, 520.0))
        .show(ui, |ui| {
            ui.label(tr("transcript-caption-append-help"));
            if included == 0 {
                ui.label(tr("transcript-caption-append-empty"));
            }
            for (index, start, end, mut text, mut included, clipped) in rows {
                ui.push_id(index, |ui| {
                    ui.separator();
                    let number = (index + 1).to_string();
                    let response = ui.checkbox(
                        &mut included,
                        ct_i18n::tr!("transcript-caption-append-include", number = number.clone()),
                    );
                    if response.changed() {
                        super::set_included(app, index, included);
                    }
                    ui.label(ct_i18n::tr!(
                        "transcript-caption-append-time",
                        number = number.clone(),
                        start = start.clock(),
                        end = end.clock()
                    ));
                    if clipped {
                        ui.label(tr("transcript-caption-append-clipped"));
                    }
                    let label =
                        ct_i18n::tr!("transcript-caption-append-text", number = number.clone());
                    ui.label(&label);
                    let response = ui.add(
                        TextEdit::multiline(&mut text)
                            .desired_width(f32::INFINITY)
                            .desired_rows(2),
                    );
                    accessible_name(&response, &label);
                    if ui.is_rect_visible(response.rect) && app.fonts.needs_cjk_for_text(&text) {
                        app.fonts.ensure_cjk(ctx, app.settings.effective_language());
                    }
                    if response.changed() {
                        super::set_text(app, index, text);
                    }
                    if ui
                        .add_enabled(
                            super::can_preview(app, index),
                            Button::new(ct_i18n::tr!(
                                "transcript-caption-append-preview",
                                number = number
                            )),
                        )
                        .clicked()
                    {
                        super::start_preview(app, ctx, index);
                    }
                });
            }
            ui.separator();
            ui.label(tr("transcript-caption-append-preview-help"));
            // Error/retirement state can remain meaningful after visible=false.
            super::show_preview(app, ui);
        });
}

#[cfg(test)]
#[path = "panel/tests.rs"]
mod tests;
