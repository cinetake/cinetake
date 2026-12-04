use super::{Click, Review, Step};
use crate::ui::direction::ShowMirrored as _;
use crate::{EditorApp, ui::widgets::accessible_name};
use ct_i18n::tr;
use ct_model::Time;
use egui::{DragValue, Ui};

fn time_field(ui: &mut Ui, key: &str, value: &mut Time, minimum: f64, maximum: f64) {
    ui.horizontal_wrapped(|ui| {
        ui.label(tr(key));
        let mut milliseconds = value.ticks() as f64 / 705_600.0;
        let response = ui.add(
            DragValue::new(&mut milliseconds)
                .speed(10.0)
                .range(minimum..=maximum)
                .suffix(" ms"),
        );
        accessible_name(&response, &tr(key));
        if response.changed() && milliseconds.is_finite() {
            // Untouched drafts retain their exact ticks, including sub-ms values.
            *value = Time((milliseconds.clamp(minimum, maximum) * 705_600.0).round() as i64);
        }
    });
}

fn coordinate(ui: &mut Ui, key: &str, value: &mut f32, minimum: f32, maximum: f32) {
    ui.label(tr(key));
    let response = ui.add(
        DragValue::new(value)
            .speed(0.01)
            .range(minimum..=maximum)
            .max_decimals(3),
    );
    accessible_name(&response, &tr(key));
}

fn edit_step(ui: &mut Ui, step: &mut Step, last: bool) {
    time_field(ui, "tutorial-duration", &mut step.duration, 100.0, 60_000.0);
    ui.label(tr("tutorial-label"));
    let response = ui.add(
        egui::TextEdit::singleline(&mut step.label)
            .char_limit(200)
            .desired_width(f32::INFINITY),
    );
    accessible_name(&response, &tr("tutorial-label"));

    let mut focus = step.focus.is_some();
    if ui.checkbox(&mut focus, tr("tutorial-focus")).changed() {
        step.focus = focus.then_some([0.2, 0.2, 0.6, 0.6]);
    }
    if let Some(rect) = &mut step.focus {
        ui.push_id("focus", |ui| {
            ui.horizontal_wrapped(|ui| {
                coordinate(ui, "tutorial-x", &mut rect[0], 0.0, 0.99);
                coordinate(ui, "tutorial-y", &mut rect[1], 0.0, 0.99);
                let max_width = (1.0 - rect[0]).max(0.01);
                let max_height = (1.0 - rect[1]).max(0.01);
                coordinate(ui, "tutorial-width", &mut rect[2], 0.01, max_width);
                coordinate(ui, "tutorial-height", &mut rect[3], 0.01, max_height);
            });
        });
    }

    let mut click = step.click.is_some();
    if ui.checkbox(&mut click, tr("tutorial-click")).changed() {
        step.click = click.then_some(Click {
            point: [0.5, 0.5],
            at: Time(step.duration.ticks() / 2),
        });
    }
    if let Some(click) = &mut step.click {
        ui.push_id("click", |ui| {
            ui.horizontal_wrapped(|ui| {
                coordinate(ui, "tutorial-x", &mut click.point[0], 0.0, 1.0);
                coordinate(ui, "tutorial-y", &mut click.point[1], 0.0, 1.0);
            });
            let end_ms = (step.duration.ticks() as f64 / 705_600.0 - 1.0).max(0.0);
            time_field(ui, "tutorial-click-time", &mut click.at, 0.0, end_ms);
        });
    }

    if last {
        ui.weak(tr("tutorial-last-cut"));
    } else {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("tutorial-transition"));
            let mut dissolve = step.dissolve > Time::ZERO;
            let before = dissolve;
            ui.selectable_value(&mut dissolve, false, tr("tutorial-cut"));
            ui.selectable_value(&mut dissolve, true, tr("tutorial-dissolve"));
            if dissolve != before {
                step.dissolve = if dissolve {
                    Time::from_millis(300)
                } else {
                    Time::ZERO
                };
            }
        });
        if step.dissolve > Time::ZERO {
            time_field(
                ui,
                "tutorial-dissolve-time",
                &mut step.dissolve,
                0.0,
                2_000.0,
            );
        }
    }
}

fn offset(steps: &[Step], end: usize) -> Time {
    // UI-only summary; the controller independently validates the complete draft.
    let ticks: i128 = steps
        .iter()
        .take(end)
        .map(|s| i128::from(s.duration.ticks()))
        .sum();
    Time(ticks.clamp(0, i128::from(i64::MAX)) as i64)
}

pub(super) fn show(ctx: &egui::Context, app: &mut EditorApp, review: &mut Review) {
    if !review.open {
        return;
    }
    let mut open = true;
    let mut apply = false;
    let mut close = false;
    let busy = review.busy();
    let scroll_height = (ctx.content_rect().height() - 210.0).max(100.0);
    egui::Window::new(tr("tutorial-title"))
        .id(egui::Id::new("screenshot-tutorial"))
        .open(&mut open)
        .collapsible(false)
        .default_width(610.0)
        .show_mirrored(ctx, |ui| {
            // The preview can grow after image analysis. Put the actions before
            // the scroll area so that growth cannot clip them out of the window.
            ui.horizontal_wrapped(|ui| {
                apply = ui
                    .add_enabled(
                        !review.busy() && review.can_apply(app),
                        egui::Button::new(tr("tutorial-insert")),
                    )
                    .clicked();
                close = ui.button(tr("tutorial-close")).clicked();
            });
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt("screenshot-tutorial-body")
                .max_height(scroll_height)
                .show(ui, |ui| {
                    ui.label(egui::RichText::new(tr("tutorial-help")).small());
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(
                                !busy && review.can_add(),
                                egui::Button::new(tr("tutorial-add")),
                            )
                            .clicked()
                            && let Some(paths) = rfd::FileDialog::new()
                                .set_title(tr("tutorial-add"))
                                .add_filter("PNG, JPEG, BMP", &["png", "jpg", "jpeg", "bmp"])
                                .pick_files()
                        {
                            review.add_paths(paths, ctx);
                        }
                        if busy {
                            ui.spinner();
                            ui.label(tr("tutorial-loading"));
                        }
                    });
                    ui.separator();
                    ui.strong(tr("tutorial-steps"));
                    if review.steps.is_empty() {
                        ui.label(tr("tutorial-empty"));
                    }
                    ui.add_enabled_ui(!busy && !review.busy(), |ui| {
                        for (index, step) in review.steps.iter().enumerate() {
                            let title = format!(
                                "{} · {} · {}",
                                index + 1,
                                offset(&review.steps, index).clock(),
                                step.source.name
                            );
                            if app.fonts.needs_cjk_for_text(&title) {
                                app.fonts.ensure_cjk(ctx, app.settings.effective_language());
                            }
                            if ui
                                .selectable_label(index == review.selected, &title)
                                .on_hover_text(step.source.path.display().to_string())
                                .clicked()
                            {
                                review.selected = index;
                                review.preview_time = offset(&review.steps, index);
                            }
                        }
                        if !review.steps.is_empty() {
                            // Keep the duplicate request's concrete selection
                            // before the older reorder controls repair a bad index.
                            let duplicate_index = review.selected;
                            let can_duplicate = review.can_duplicate(app);
                            review.selected = review.selected.min(review.steps.len() - 1);
                            let index = review.selected;
                            let last = index + 1 == review.steps.len();
                            let mut move_to = None;
                            let mut remove = false;
                            let mut duplicate = false;
                            ui.horizontal_wrapped(|ui| {
                                if ui
                                    .add_enabled(index > 0, egui::Button::new(tr("tutorial-up")))
                                    .clicked()
                                {
                                    move_to = Some(index - 1);
                                }
                                if ui
                                    .add_enabled(!last, egui::Button::new(tr("tutorial-down")))
                                    .clicked()
                                {
                                    move_to = Some(index + 1);
                                }
                                duplicate = ui
                                    .add_enabled(
                                        can_duplicate,
                                        egui::Button::new(tr("tutorial-duplicate-step")),
                                    )
                                    .clicked();
                                remove = ui.button(tr("tutorial-remove")).clicked();
                            });
                            if remove {
                                review.steps.remove(index);
                                review.selected = index.min(review.steps.len().saturating_sub(1));
                                review.preview_time = offset(&review.steps, review.selected);
                            } else if let Some(destination) = move_to {
                                review.steps.swap(index, destination);
                                review.selected = destination;
                                review.preview_time = offset(&review.steps, destination);
                            } else if duplicate {
                                review.duplicate_selected(app, duplicate_index);
                            } else {
                                ui.separator();
                                ui.push_id(index, |ui| {
                                    edit_step(ui, &mut review.steps[index], last)
                                });
                                if app.fonts.needs_cjk_for_text(&review.steps[index].label) {
                                    app.fonts.ensure_cjk(ctx, app.settings.effective_language());
                                }
                                if !last && let Some(effective) = review.effective_dissolve(index) {
                                    ui.weak(format!(
                                        "{}: {} ms",
                                        tr("tutorial-effective-dissolve"),
                                        effective.ticks() as f64 / 705_600.0
                                    ));
                                }
                            }
                        }
                    });
                    if !review.steps.is_empty() {
                        ui.separator();
                        let total = offset(&review.steps, review.steps.len());
                        ui.label(format!("{}: {}", tr("tutorial-total"), total.clock()));
                        ui.label(format!(
                            "{}: {}",
                            tr("tutorial-placement"),
                            review.start.clock()
                        ));
                        ui.strong(tr("tutorial-preview"));
                        time_field(
                            ui,
                            "tutorial-preview-time",
                            &mut review.preview_time,
                            0.0,
                            total.ticks() as f64 / 705_600.0,
                        );
                        review.show_preview(ui, app);
                    }
                    if let Some(error) = &review.error {
                        if app.fonts.needs_cjk_for_text(error) {
                            app.fonts.ensure_cjk(ctx, app.settings.effective_language());
                        }
                        ui.colored_label(ui.visuals().error_fg_color, error);
                    }
                });
        });
    if close || !open {
        review.open = false;
    } else if apply {
        review.apply(app);
    }
}
