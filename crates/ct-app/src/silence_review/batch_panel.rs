//! Included ranges are explicit snapshots, independent of the current review range.
use super::*;
use ct_i18n::tr;
use egui::{Button, RichText, Ui};

pub(super) fn show(ui: &mut Ui, app: &mut EditorApp) {
    ui.separator();
    ui.strong(tr("silence-batch-title"));
    let count = batch::marked_count(app);
    ui.label(ct_i18n::tr!("silence-batch-count", count = count as i64));
    let current = batch::current_index(app).ok();
    let included = current.and_then(|index| {
        batch::marked_ranges(app)
            .find(|(candidate, _)| *candidate == index)
            .map(|(_, range)| range.clone())
    });
    if let Some(range) = &included {
        ui.label(ct_i18n::tr!(
            "silence-batch-included-range",
            start = range.start.clock(),
            end = range.end.clock()
        ));
    }
    ui.horizontal_wrapped(|ui| {
        let command = commands::Command::Mark;
        let key = if included.is_some() {
            "silence-batch-update"
        } else {
            "silence-batch-mark"
        };
        if ui
            .add_enabled(command.enabled(app), Button::new(tr(key)))
            .clicked()
        {
            command.execute(app, ui.ctx());
        }
        let command = commands::Command::Remove;
        if ui
            .add_enabled(command.enabled(app), Button::new(command.label()))
            .clicked()
        {
            command.execute(app, ui.ctx());
        }
    });
    if let Err(batch::BatchError::Limit) = batch::can_mark(app) {
        ui.label(RichText::new(tr("silence-batch-limit")).small());
    }
    let command = commands::Command::ClearMarked;
    if ui
        .add_enabled(command.enabled(app), Button::new(command.label()))
        .clicked()
    {
        command.execute(app, ui.ctx());
    }
    ui.label(RichText::new(tr("silence-batch-scope")).small());
    let command = commands::Command::ApplyMarked;
    let eligibility = batch::can_apply(app);
    if ui
        .add_enabled(eligibility.is_ok(), Button::new(command.label()))
        .clicked()
    {
        command.execute(app, ui.ctx());
    }
    if batch::marked_count(app) > 0
        && let Err(error) = eligibility
        && let Some(key) = error.key()
    {
        ui.label(RichText::new(tr(key)).small());
    }
}
