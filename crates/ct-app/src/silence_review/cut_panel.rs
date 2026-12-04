//! Runtime-only bounds; the explicit command owns the single timeline edit.
use super::*;
use crate::ui::direction::GridExt as _;
use ct_i18n::tr;
use egui::{Button, DragValue, RichText, Ui};

pub(super) fn show(ui: &mut Ui, app: &mut EditorApp) {
    ui.separator();
    ui.strong(tr("silence-cut-title"));
    if let Some(bounds) = review_bounds(app)
        && let Some((start, end)) = app.state.timeline.range
    {
        egui::Grid::new("silence_cut_bounds")
            .num_columns(2)
            .show_in_direction(ui, |ui| {
                for (key, is_start) in [("silence-cut-start", true), ("silence-cut-end", false)] {
                    // Read the current draft again: the first field may have
                    // changed it in this pass. Merely painting never writes Time.
                    let (start, end) = app.state.timeline.range.unwrap_or((start, end));
                    let value = if is_start { start } else { end };
                    let range = if is_start {
                        bounds.start.as_seconds()..=(end - Time(1)).as_seconds()
                    } else {
                        (start + Time(1)).as_seconds()..=bounds.end.as_seconds()
                    };
                    let mut seconds = value.as_seconds();
                    crate::ui::direction::cells(
                        ui,
                        |ui| {
                            ui.label(tr(key));
                        },
                        |ui| {
                            let response = ui.add(
                                DragValue::new(&mut seconds)
                                    .speed(0.001)
                                    .fixed_decimals(3)
                                    .range(range),
                            );
                            crate::ui::widgets::accessible_name(&response, &tr(key));
                            if response.changed() {
                                adjust(app, is_start, Time::from_seconds(seconds));
                            }
                        },
                    );
                }
            });
    }
    ui.label(RichText::new(tr("silence-cut-scope")).small());
    let eligibility = current_cut(app);
    let command = commands::Command::Apply;
    if ui
        .add_enabled(eligibility.is_ok(), Button::new(command.label()))
        .clicked()
    {
        command.execute(app, ui.ctx());
    }
    if let Err(error) = eligibility {
        ui.label(RichText::new(tr(error.key())).small());
    }
    batch_panel::show(ui, app);
}
