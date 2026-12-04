//! Separate collapsed local-mix controls, appended after the source/batch UI.
use super::*;
use crate::ui::direction::GridExt as _;
use crate::{silence_review::commands::Command, ui::widgets::accessible_name};
use ct_i18n::tr;
use egui::{Button, DragValue, RichText, Ui};

pub(in crate::silence_review) fn show(ui: &mut Ui, app: &mut EditorApp) {
    let expanded = app.silence_review.composition.expanded;
    let response = egui::CollapsingHeader::new(tr("composition-silence-title"))
        .id_salt("composition_silence_review")
        .open(Some(expanded))
        .show(ui, |ui| contents(ui, app));
    if response.header_response.clicked() {
        if expanded {
            close(app);
        } else {
            app.silence_review.composition.expanded = true;
        }
    }
}

fn contents(ui: &mut Ui, app: &mut EditorApp) {
    ui.label(RichText::new(tr("composition-silence-scope")).small());
    ui.label(RichText::new(tr("composition-silence-limits")).small());
    egui::Grid::new("composition_silence_settings")
        .num_columns(2)
        .show_in_direction(ui, |ui| {
            let settings = &mut app.silence_review.composition.settings;
            for (key, field) in [
                ("composition-silence-minimum", &mut settings.minimum_ms),
                ("composition-silence-padding", &mut settings.padding_ms),
            ] {
                crate::ui::direction::cells(
                    ui,
                    |ui| {
                        ui.label(tr(key));
                    },
                    |ui| {
                        let response = ui.add(DragValue::new(field).range(
                            if key == "composition-silence-minimum" {
                                10..=60_000
                            } else {
                                0..=10_000
                            },
                        ));
                        accessible_name(&response, &tr(key));
                    },
                );
            }
            crate::ui::direction::cells(
                ui,
                |ui| {
                    ui.label(tr("composition-silence-threshold"));
                },
                |ui| {
                    let response = ui.add(
                        DragValue::new(&mut settings.threshold_db)
                            .range(-120.0..=0.0)
                            .speed(0.5),
                    );
                    accessible_name(&response, &tr("composition-silence-threshold"));
                },
            );
        });
    update(app, ui.ctx());
    ui.horizontal_wrapped(|ui| {
        for command in [
            Command::CompositionAnalyze,
            Command::CompositionCancel,
            Command::CompositionClose,
        ] {
            if ui
                .add_enabled(command.enabled(app), Button::new(command.label()))
                .clicked()
            {
                command.execute(app, ui.ctx());
            }
        }
    });
    let review = &app.silence_review.composition;
    match review.phase {
        Phase::Pending => {
            ui.spinner();
            ui.label(tr("composition-silence-pending"));
        }
        Phase::Cancelled => {
            ui.label(tr("composition-silence-cancelled"));
        }
        Phase::Failed => {
            ui.label(tr("composition-silence-refused"));
            if let Some(error) = &review.error {
                ui.label(RichText::new(error).small());
            }
        }
        Phase::Stale => {
            ui.label(tr("composition-silence-stale"));
        }
        Phase::Ready => results(ui, app),
        Phase::Idle => {}
    }
    if app.silence_review.composition.phase == Phase::Ready || super::batch::marked_count(app) > 0 {
        super::batch_panel::show(ui, app);
    }
    if app.silence_review.composition.is_busy()
        && app.silence_review.composition.phase != Phase::Pending
    {
        ui.label(tr("composition-silence-retiring"));
    }
    if !can_start(app) && app.silence_review.composition.phase == Phase::Idle {
        ui.label(RichText::new(tr("composition-silence-admission")).small());
        if let Err(error) = engine::scope_end(app.project()) {
            ui.label(RichText::new(error.to_string()).small());
        } else if let Err(error) = engine::audio_media(app.project()) {
            ui.label(RichText::new(error.to_string()).small());
        }
    }
}

fn results(ui: &mut Ui, app: &mut EditorApp) {
    let ranges = ranges(app);
    if ranges.is_empty() {
        ui.label(tr("composition-silence-empty"));
        return;
    }
    ui.horizontal_wrapped(|ui| {
        for command in [Command::CompositionPrevious, Command::CompositionNext] {
            if ui
                .add_enabled(command.enabled(app), Button::new(command.label()))
                .clicked()
            {
                command.execute(app, ui.ctx());
            }
        }
    });
    let selected = app.silence_review.composition.selected;
    let reveal = app.silence_review.composition.reveal.take();
    let pitch = 26.0 + ui.spacing().item_spacing.y;
    let mut scroll = egui::ScrollArea::vertical()
        .id_salt("composition_silence_results")
        .max_height(160.0);
    if let Some(index) = reveal {
        scroll = scroll.vertical_scroll_offset(index as f32 * pitch);
    }
    let mut clicked = None;
    let area = scroll.show_rows(ui, 26.0, ranges.len(), |ui, rows| {
        for index in rows {
            let range = &ranges[index];
            let label = ct_i18n::tr!(
                "composition-silence-select",
                start = range.start.clock(),
                end = range.end.clock()
            );
            if ui
                .add_sized(
                    [ui.available_width(), 26.0],
                    Button::new(label)
                        .truncate()
                        .selected(selected == Some(index)),
                )
                .clicked()
            {
                clicked = Some(index);
            }
        }
    });
    if reveal.is_some() {
        ui.scroll_to_rect(area.inner_rect, Some(egui::Align::BOTTOM));
    }
    if let Some(index) = clicked {
        select(app, index);
    }
    if let Some(bounds) = bounds(app)
        && let Some(draft) = app.silence_review.composition.draft.clone()
    {
        for (key, start) in [
            ("composition-silence-start", true),
            ("composition-silence-end", false),
        ] {
            let current = app
                .silence_review
                .composition
                .draft
                .clone()
                .unwrap_or_else(|| draft.clone());
            let value = if start { current.start } else { current.end };
            let limit = if start {
                bounds.start.as_seconds()..=(current.end - Time(1)).as_seconds()
            } else {
                (current.start + Time(1)).as_seconds()..=bounds.end.as_seconds()
            };
            ui.horizontal(|ui| {
                ui.label(tr(key));
                let mut seconds = value.as_seconds();
                let response = ui.add(
                    DragValue::new(&mut seconds)
                        .range(limit)
                        .speed(0.001)
                        .fixed_decimals(3),
                );
                accessible_name(&response, &tr(key));
                if response.changed() && seconds.is_finite() {
                    adjust(app, start, Time::from_seconds(seconds));
                }
            });
        }
    }
    ui.label(RichText::new(tr("composition-silence-cut-scope")).small());
    let command = Command::CompositionApply;
    if ui
        .add_enabled(command.enabled(app), Button::new(command.label()))
        .clicked()
    {
        command.execute(app, ui.ctx());
    }
    if let Err(error) = current_cut(app) {
        let key = match error {
            CutError::Stale => "composition-silence-stale",
            CutError::Locked => "composition-silence-locked",
            other => other.key(),
        };
        ui.label(RichText::new(tr(key)).small());
    }
}
