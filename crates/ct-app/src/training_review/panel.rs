use super::*;
use crate::ui::direction::ShowMirrored as _;
use crate::ui::widgets::accessible_name;
use ct_model::training::MAX_WEIGHT;
use egui::{
    Align2, Color32, DragValue, FontId, Rect, RichText, Sense, Stroke, StrokeKind, TextEdit, Ui,
    pos2, vec2,
};

fn text(ui: &mut Ui, app: &mut EditorApp, label: &str) {
    let response = ui.add(egui::Label::new(label).wrap());
    if ui.is_rect_visible(response.rect) && app.fonts.needs_cjk_for_text(label) {
        app.fonts
            .ensure_cjk(ui.ctx(), app.settings.effective_language());
    }
}

fn edit_text(ui: &mut Ui, label: &str, value: &mut String, multiline: bool) {
    ui.label(label);
    let edit = if multiline {
        TextEdit::multiline(value).desired_rows(2)
    } else {
        TextEdit::singleline(value)
    };
    let response = ui.add(edit.char_limit(8192).desired_width(f32::INFINITY));
    accessible_name(&response, label);
}

fn time(ui: &mut Ui, key: &str, value: &mut Time) {
    ui.horizontal(|ui| {
        ui.label(tr(key));
        let mut ms = value.ticks() as f64 / 705_600.0;
        let response = ui.add(DragValue::new(&mut ms).speed(1.0).suffix(" ms"));
        accessible_name(&response, &tr(key));
        if response.changed() && ms.is_finite() {
            let ticks = (ms * 705_600.0).round();
            if ticks >= 0.0 && ticks < i64::MAX as f64 {
                *value = Time(ticks as i64);
            }
        }
    });
}

fn question(ui: &mut Ui, q: &mut Question, saved: &mut SavedChoicesById) {
    time(ui, "training-time", &mut q.time);
    edit_text(ui, &tr("training-prompt"), &mut q.prompt, true);
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("training-question-type"));
        let mut kind = q.kind;
        for (value, key) in [
            (QuestionKind::SingleChoice, "training-type-single"),
            (QuestionKind::MultipleAnswers, "training-type-multiple"),
            (QuestionKind::TrueFalse, "training-type-true-false"),
        ] {
            ui.radio_value(&mut kind, value, tr(key));
        }
        super::set_kind(q, kind, saved);
    });
    ui.horizontal(|ui| {
        ui.label(tr("training-weight"));
        let response = ui.add(DragValue::new(&mut q.weight).range(1..=MAX_WEIGHT));
        accessible_name(&response, &tr("training-weight"));
    });
    if q.kind == QuestionKind::TrueFalse {
        // The two options are fixed by the type; only the correct one is chosen.
        ui.label(tr("training-correct-choice"));
        for (i, key) in ["training-true", "training-false"].into_iter().enumerate() {
            ui.radio_value(&mut q.correct, i, tr(key));
        }
    } else {
        choices(ui, q);
    }
    edit_text(
        ui,
        &tr("training-feedback-correct"),
        &mut q.correct_feedback,
        true,
    );
    edit_text(
        ui,
        &tr("training-feedback-incorrect"),
        &mut q.incorrect_feedback,
        true,
    );
}

/// Editable choices with a radio (single choice) or checkbox (multiple answers) each.
fn choices(ui: &mut Ui, q: &mut Question) {
    let multiple = q.kind == QuestionKind::MultipleAnswers;
    ui.label(tr(if multiple {
        "training-multiple-help"
    } else {
        "training-correct-choice"
    }));
    let mut remove = None;
    let mut toggle = None;
    let count = q.choices.len();
    for (i, choice) in q.choices.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            let label = format!("{} {}", tr("training-choice"), i + 1);
            let text = format!("{} {}", tr("training-correct"), i + 1);
            let name = format!("{} {}", tr("training-correct-choice"), i + 1);
            if multiple {
                let mut on = q.correct_choices.contains(&i);
                let response = ui.checkbox(&mut on, text);
                accessible_name(&response, &name);
                if response.changed() {
                    toggle = Some((i, on));
                }
            } else {
                let response = ui.radio_value(&mut q.correct, i, text);
                accessible_name(&response, &name);
            }
            let response = ui.add(
                TextEdit::singleline(choice)
                    .char_limit(8192)
                    .desired_width(300.0),
            );
            accessible_name(&response, &label);
            let label = format!("{} {}", tr("training-remove-choice"), i + 1);
            if ui
                .add_enabled(count > 2, egui::Button::new(&label))
                .clicked()
            {
                remove = Some(i);
            }
        });
    }
    if let Some((i, on)) = toggle {
        super::set_choice_correct(q, i, on);
    }
    if let Some(i) = remove {
        super::remove_choice(q, i);
    }
    if multiple && q.correct_choices.is_empty() {
        ui.label(RichText::new(tr("training-needs-correct")).color(Color32::YELLOW));
    }
    if ui
        .add_enabled(
            q.choices.len() < 8,
            egui::Button::new(tr("training-add-choice")),
        )
        .clicked()
    {
        q.choices
            .push(format!("{} {}", tr("training-choice"), q.choices.len() + 1));
    }
}

fn hotspot(ui: &mut Ui, h: &mut Hotspot) {
    edit_text(ui, &tr("training-label"), &mut h.label, false);
    time(ui, "training-start", &mut h.start);
    time(ui, "training-end", &mut h.end);
    time(ui, "training-target", &mut h.target);
    ui.label(tr("training-rectangle"));
    ui.horizontal_wrapped(|ui| {
        for (i, key) in [
            "training-x",
            "training-y",
            "training-width",
            "training-height",
        ]
        .iter()
        .enumerate()
        {
            ui.label(tr(key));
            let response = ui.add(DragValue::new(&mut h.rect[i]).speed(0.01).range(0.0..=1.0));
            accessible_name(&response, &tr(key));
        }
    });
}

fn preview(ui: &mut Ui, draft: &Training, selected: Option<Item>, at: Time, canvas: [u32; 2]) {
    ui.label(RichText::new(tr("training-preview")).strong());
    let width = ui.available_width().clamp(1.0, 560.0);
    let ratio = canvas[0].max(1) as f32 / canvas[1].max(1) as f32;
    let (area, _) = ui.allocate_exact_size(vec2(width, 210.0), Sense::hover());
    let video_size = if width / 210.0 > ratio {
        vec2(210.0 * ratio, 210.0)
    } else {
        vec2(width, width / ratio)
    };
    let video = Rect::from_center_size(area.center(), video_size);
    ui.painter().rect_filled(video, 0.0, Color32::from_gray(24));
    for h in &draft.hotspots {
        if h.start <= at && at < h.end && h.rect.iter().all(|v| v.is_finite()) {
            let [x, y, w, height] = h.rect.map(|v| v.clamp(0.0, 1.0) as f32);
            let rect = Rect::from_min_size(
                pos2(
                    video.left() + x * video.width(),
                    video.top() + y * video.height(),
                ),
                vec2(w * video.width(), height * video.height()),
            );
            ui.painter().rect_stroke(
                rect,
                2.0,
                Stroke::new(2.0, Color32::LIGHT_BLUE),
                StrokeKind::Inside,
            );
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                h.label.chars().take(48).collect::<String>(),
                FontId::proportional(13.0),
                Color32::WHITE,
            );
        }
    }
    if let Some(Item::Question(i)) = selected
        && let Some(q) = draft.questions.get(i)
    {
        ui.painter().text(
            video.center(),
            Align2::CENTER_CENTER,
            q.prompt.chars().take(64).collect::<String>(),
            FontId::proportional(16.0),
            Color32::WHITE,
        );
    }
}

pub fn show_window(app: &mut EditorApp, ctx: &egui::Context) {
    if !app.training_review.open {
        return;
    }
    super::update(app);
    let mut review = std::mem::take(&mut app.training_review);
    let duration = app.root_project().timeline.end();
    let canvas = app.root_project().settings.canvas;
    let mut open = true;
    let mut apply = false;
    let mut cancel = false;
    egui::Window::new(tr("training-title"))
        .id(egui::Id::new("training-review"))
        .open(&mut open)
        .default_width(650.0)
        .default_height(650.0)
        .max_height((ctx.content_rect().height() - 120.0).max(240.0))
        .vscroll(true)
        .show_mirrored(ctx, |ui| {
            ui.label(tr("training-help"));
            if review.stale {
                ui.label(RichText::new(tr("training-stale")).color(Color32::YELLOW));
            }
            ui.add_enabled_ui(!review.stale, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let can_add = app.state.playhead >= Time::ZERO && app.state.playhead < duration;
                    let questions = review.draft.as_ref().map_or(256, |d| d.questions.len());
                    let hotspots = review.draft.as_ref().map_or(256, |d| d.hotspots.len());
                    if ui
                        .add_enabled(
                            can_add && questions < 256,
                            egui::Button::new(tr("training-add-question")),
                        )
                        .clicked()
                    {
                        super::add(&mut review, true, app.state.playhead, duration);
                    }
                    if ui
                        .add_enabled(
                            can_add && hotspots < 256,
                            egui::Button::new(tr("training-add-hotspot")),
                        )
                        .clicked()
                    {
                        super::add(&mut review, false, app.state.playhead, duration);
                    }
                });
                let Some(draft) = &mut review.draft else {
                    return;
                };
                ui.horizontal(|ui| {
                    ui.label(tr("training-threshold"));
                    let response = ui.add(
                        DragValue::new(&mut draft.pass_percent)
                            .range(0..=100)
                            .suffix(" %"),
                    );
                    accessible_name(&response, &tr("training-threshold"));
                });
                ui.label(RichText::new(tr("training-questions")).strong());
                for (i, q) in draft.questions.iter().enumerate() {
                    let label = format!("{} · {}", q.time.clock(), q.prompt);
                    if ui
                        .selectable_label(review.selected == Some(Item::Question(i)), &label)
                        .clicked()
                    {
                        review.selected = Some(Item::Question(i));
                        review.preview_time = q.time;
                    }
                    if app.fonts.needs_cjk_for_text(&label) {
                        app.fonts.ensure_cjk(ctx, app.settings.effective_language());
                    }
                }
                ui.label(RichText::new(tr("training-hotspots")).strong());
                for (i, h) in draft.hotspots.iter().enumerate() {
                    let label = format!("{}–{} · {}", h.start.clock(), h.end.clock(), h.label);
                    if ui
                        .selectable_label(review.selected == Some(Item::Hotspot(i)), &label)
                        .clicked()
                    {
                        review.selected = Some(Item::Hotspot(i));
                        review.preview_time = h.start;
                    }
                    if app.fonts.needs_cjk_for_text(&label) {
                        app.fonts.ensure_cjk(ctx, app.settings.effective_language());
                    }
                }
                if let Some(selected) = review.selected {
                    let (i, count) = match selected {
                        Item::Question(i) => (i, draft.questions.len()),
                        Item::Hotspot(i) => (i, draft.hotspots.len()),
                    };
                    if i >= count {
                        review.selected = None;
                        return;
                    }
                    let mut movement = None;
                    let mut delete = false;
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(i > 0, egui::Button::new(tr("training-up")))
                            .clicked()
                        {
                            movement = Some(i - 1);
                        }
                        if ui
                            .add_enabled(i + 1 < count, egui::Button::new(tr("training-down")))
                            .clicked()
                        {
                            movement = Some(i + 1);
                        }
                        delete = ui.button(tr("training-delete")).clicked();
                    });
                    if delete {
                        match selected {
                            Item::Question(i) => {
                                let removed = draft.questions.remove(i);
                                review.saved_choices.remove(&removed.id);
                            }
                            Item::Hotspot(i) => {
                                draft.hotspots.remove(i);
                            }
                        }
                        review.selected = None;
                    } else if let Some(j) = movement {
                        match selected {
                            Item::Question(i) => {
                                draft.questions.swap(i, j);
                                review.selected = Some(Item::Question(j));
                            }
                            Item::Hotspot(i) => {
                                draft.hotspots.swap(i, j);
                                review.selected = Some(Item::Hotspot(j));
                            }
                        }
                    } else {
                        ui.separator();
                        match selected {
                            Item::Question(i) => {
                                question(ui, &mut draft.questions[i], &mut review.saved_choices)
                            }
                            Item::Hotspot(i) => hotspot(ui, &mut draft.hotspots[i]),
                        }
                    }
                }
                ui.separator();
                time(ui, "training-preview-time", &mut review.preview_time);
                preview(ui, draft, review.selected, review.preview_time, canvas);
            });
            if let Some(draft) = &review.draft {
                if let Err(error) = draft.validate() {
                    text(ui, app, &tr("training-invalid"));
                    // An unmarked multiple-answer key has a localized hint; the
                    // model's message for it is English only. The selected
                    // question already shows that hint next to its choices.
                    let unmarked = |question: &Question| {
                        question.kind == QuestionKind::MultipleAnswers
                            && question.correct_choices.is_empty()
                    };
                    if draft.questions.iter().any(unmarked) {
                        let shown = matches!(review.selected, Some(Item::Question(i))
                        if draft.questions.get(i).is_some_and(unmarked));
                        if !shown {
                            text(ui, app, &tr("training-needs-correct"));
                        }
                    } else {
                        text(ui, app, &error);
                    }
                } else if draft.validate_for_duration(duration).is_err() {
                    text(ui, app, &tr("training-outside"));
                }
            }
            if let Some(error) = &review.error {
                text(ui, app, error);
            }
            ui.separator();
            ui.horizontal(|ui| {
                apply = ui
                    .add_enabled(
                        !review.stale
                            && review.draft.as_ref().is_some_and(|d| d.validate().is_ok()),
                        egui::Button::new(tr("training-apply")),
                    )
                    .clicked();
                cancel = ui.button(tr("training-cancel")).clicked();
            });
        });
    app.training_review = review;
    if !open || cancel {
        super::close(app);
    } else if apply {
        super::apply(app);
    }
}
