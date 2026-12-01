//! Explicit included snapshots; no auto-selection and no mutation during paint.
use super::*;
use crate::silence_review::commands::Command;
use ct_i18n::tr;
use egui::{Button, RichText, Ui};

pub(super) fn show(ui: &mut Ui, app: &mut EditorApp) {
    ui.separator();
    ui.strong(tr("composition-silence-batch-title"));
    ui.label(ct_i18n::tr!(
        "composition-silence-batch-count",
        count = batch::marked_count(app) as i64
    ));
    ui.horizontal_wrapped(|ui| {
        for command in [
            Command::CompositionMark,
            Command::CompositionRemove,
            Command::CompositionClearMarked,
        ] {
            if ui
                .add_enabled(command.enabled(app), Button::new(command.label()))
                .clicked()
            {
                command.execute(app, ui.ctx());
            }
        }
    });
    let included: Vec<_> = batch::marked_ranges(app).collect();
    if !included.is_empty() {
        egui::ScrollArea::vertical()
            .id_salt("composition_included_cuts")
            .max_height(120.0)
            .show_rows(ui, 24.0, included.len(), |ui, rows| {
                for row in rows {
                    let (index, range) = included[row];
                    let label = ct_i18n::tr!(
                        "composition-silence-batch-row",
                        index = (index + 1) as i64,
                        start = range.start.clock(),
                        end = range.end.clock()
                    );
                    ui.add(egui::Label::new(&label).truncate())
                        .on_hover_text(label);
                }
            });
    }
    ui.label(RichText::new(tr("composition-silence-batch-hint")).small());
    let command = Command::CompositionApplyMarked;
    if ui
        .add_enabled(command.enabled(app), Button::new(command.label()))
        .clicked()
    {
        command.execute(app, ui.ctx());
    }
    if batch::marked_count(app) > 0
        && let Err(error) = batch::can_apply(app)
        && let Some(key) = error.key()
    {
        ui.label(RichText::new(tr(key)).small());
    }
    if let Err(batch::BatchError::Limit) = batch::can_mark(app) {
        ui.label(RichText::new(tr("composition-silence-batch-limit")).small());
    }
}
