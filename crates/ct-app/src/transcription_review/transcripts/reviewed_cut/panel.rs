//! Manual boundary review. Only explicit widget actions change the controller.

use super::{Boundary, panel_view};
use crate::{EditorApp, ui::widgets::accessible_name};
use ct_i18n::tr;
use ct_model::Time;
use egui::{Button, Context, DragValue, ScrollArea, Ui};

pub fn show_window(app: &mut EditorApp, ctx: &Context) {
    if panel_view(app).is_none() {
        return;
    }
    let mut opened = true;
    egui::Window::new(tr("transcript-cut-title"))
        .id(egui::Id::new("transcript-reviewed-cut"))
        .open(&mut opened)
        .default_width(560.0)
        .show(ctx, |ui| {
            crate::ui::direction::content(ui, |ui| contents(ui, app, ctx))
        });
    if !opened {
        super::close(app);
    }
}

fn contents(ui: &mut Ui, app: &mut EditorApp, ctx: &Context) {
    let Some(view) = panel_view(app) else {
        return;
    };
    let mut leave = false;
    // These controls remain reachable when instructions wrap on narrow windows.
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(view.can_apply, Button::new(tr("transcript-cut-apply")))
            .clicked()
        {
            leave = super::apply(app, ctx);
        }
        if ui
            .add_enabled(view.can_stop, Button::new(tr("transcript-span-stop")))
            .clicked()
        {
            super::stop(app);
        }
        if ui.button(tr("transcript-cut-close")).clicked() {
            super::close(app);
            leave = true;
        }
    });
    if leave {
        return;
    }
    ui.separator();
    ScrollArea::vertical()
        .id_salt("transcript-reviewed-cut-content")
        .max_height(ui.available_height().clamp(80.0, 520.0))
        .show(ui, |ui| {
            ui.label(tr("transcript-cut-help"));
            ui.label(tr("transcript-cut-scope"));
            if !view.selected_text.is_empty() {
                ui.strong(tr("transcript-word-selection-title"));
                for text in &view.selected_text {
                    let response = ui.label(text);
                    if ui.is_rect_visible(response.rect) && app.fonts.needs_cjk_for_text(text) {
                        app.fonts
                            .ensure_cjk(ui.ctx(), app.settings.effective_language());
                    }
                }
                ui.label(tr("transcript-word-selection-help"));
            }
            boundary_row(ui, app, Boundary::Start, true);
            boundary_row(ui, app, Boundary::End, false);

            let Some(view) = panel_view(app) else {
                return;
            };
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        view.can_preview,
                        Button::new(tr("transcript-cut-preview-range")),
                    )
                    .clicked()
                {
                    super::preview(app);
                }
                if ui
                    .add_enabled(
                        view.can_clear_preview,
                        Button::new(tr("transcript-cut-clear-range")),
                    )
                    .clicked()
                {
                    super::clear_preview(app);
                }
            });

            let Some(view) = panel_view(app) else {
                return;
            };
            ui.horizontal_wrapped(|ui| {
                let label = tr("transcript-cut-context");
                ui.label(&label);
                let mut context = view.context_ms;
                let response = ui.add(DragValue::new(&mut context).range(0..=1000));
                accessible_name(&response, &label);
                if response.changed() && context != view.context_ms {
                    super::set_context(app, context);
                }
            });

            // Boundary/context changes can revoke confirmation in the same frame.
            let Some(view) = panel_view(app) else {
                return;
            };
            ui.label(ct_i18n::tr!(
                "transcript-cut-affected",
                clips = view.affected_clips.to_string(),
                tracks = view.affected_tracks.to_string()
            ));
            let mut confirmed = view.confirmed;
            let response = ui.add_enabled(
                view.start.is_some() && view.end.is_some(),
                egui::Checkbox::new(&mut confirmed, tr("transcript-cut-confirm")),
            );
            if response.changed() && confirmed != view.confirmed {
                super::confirm(app, confirmed);
            }

            let Some(view) = panel_view(app) else {
                return;
            };
            ui.horizontal_wrapped(|ui| {
                for (after, key) in [
                    (false, "transcript-cut-original"),
                    (true, "transcript-cut-after"),
                ] {
                    if ui
                        .add_enabled(view.can_audition, Button::new(tr(key)))
                        .clicked()
                    {
                        super::audition(app, ctx, after);
                    }
                }
            });
            if let Some(view) = panel_view(app) {
                if let Some(key) = view.status {
                    ui.label(tr(key));
                }
                if let Some(key) = view.error {
                    ui.label(tr(key));
                }
            }
            // A renderless editor cannot display either picture surface. Keep
            // its existing manual/audio review layout instead of adding inert
            // picture controls and an unnecessary scrolling requirement.
            if app.canvas_renderer.is_some()
                && let Some(view) = panel_view(app)
            {
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            view.can_preview_pictures,
                            Button::new(tr("transcript-cut-pictures")),
                        )
                        .clicked()
                    {
                        super::visual_preview::start(app, ctx);
                    }
                    if ui
                        .add_enabled(
                            view.can_stop_pictures,
                            Button::new(tr("transcript-cut-pictures-clear")),
                        )
                        .clicked()
                    {
                        super::visual_preview::stop(app);
                    }
                });
                if view.pictures_audio_reactive {
                    ui.label(tr("transcript-cut-pictures-audio-reactive"));
                } else if view.pictures_retiring {
                    ui.label(tr("transcript-cut-pictures-retiring"));
                }
                super::visual_preview::show(ui, app);
            }
        });
}

fn boundary_row(ui: &mut Ui, app: &mut EditorApp, boundary: Boundary, start: bool) {
    let Some(view) = panel_view(app) else {
        return;
    };
    let (value, label, button) = if start {
        (
            view.start,
            "transcript-cut-start",
            "transcript-cut-start-playhead",
        )
    } else {
        (
            view.end,
            "transcript-cut-end",
            "transcript-cut-end-playhead",
        )
    };
    let mut from_playhead = false;
    let mut edited = None;
    let mut frame_step = None;
    ui.push_id(label, |ui| {
        ui.horizontal_wrapped(|ui| {
            let label = tr(label);
            ui.label(&label);
            edited = time_field(ui, &label, value);
            if value.is_none() {
                ui.label(tr("transcript-cut-unset"));
            }
            for (forward, glyph, key) in [
                (false, "‹", "action-prev-frame"),
                (true, "›", "action-next-frame"),
            ] {
                let name = format!("{label}: {}", tr(key));
                let response = ui
                    .add_enabled(
                        super::frame_step::target(app, boundary, forward).is_some(),
                        Button::new(glyph).small(),
                    )
                    .on_hover_text(&name);
                accessible_name(&response, &name);
                if response.clicked() {
                    frame_step = Some(forward);
                }
            }
            from_playhead = ui.button(tr(button)).clicked();
        });
    });
    // A playhead action is explicit even when its value is zero. The zero shown
    // in an unset field is only an editing affordance, never an adopted bound.
    if from_playhead {
        super::use_playhead(app, boundary);
    } else if let Some(value) = edited {
        super::set_boundary(app, boundary, value);
    } else if let Some(forward) = frame_step {
        super::frame_step::step(app, boundary, forward);
    }
}

fn time_field(ui: &mut Ui, label: &str, value: Option<Time>) -> Option<Time> {
    let original = value.unwrap_or(Time::ZERO).ticks() as f64 / 705_600.0;
    let mut milliseconds = original;
    let response = ui.add(DragValue::new(&mut milliseconds).speed(1.0).max_decimals(6));
    accessible_name(&response, label);
    if !response.changed() || milliseconds == original || !milliseconds.is_finite() {
        return None;
    }
    let ticks = (milliseconds * 705_600.0).round();
    if ticks < i64::MIN as f64 || ticks >= i64::MAX as f64 {
        return None;
    }
    let edited = Time(ticks as i64);
    (Some(edited) != value).then_some(edited)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn painting_time_fields_never_adopts_defaults_or_rounds_stored_bounds() {
        let ctx = Context::default();
        for value in [
            None,
            Some(Time::ZERO),
            Some(Time(705_600_001)),
            Some(Time::MAX),
        ] {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                assert_eq!(time_field(ui, "Boundary", value), None);
            });
            output.textures_delta.clear();
        }
    }
}
