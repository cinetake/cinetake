use super::*;
use crate::ui::direction::ShowMirrored as _;
use crate::ui::widgets::ComboBoxExt as _;
use crate::ui::widgets::accessible_name;
use ct_model::Easing;
use ct_model::timed_layout::{Aspect, CameraShape, MAX_SEGMENTS, Preset, Segment};
use egui::{ComboBox, DragValue, Ui};

#[derive(Default)]
struct Intent {
    review: bool,
    screen_only: bool,
    apply: bool,
    detach: bool,
    preview: bool,
    close: bool,
}

fn sum(a: Time, b: Time) -> Option<Time> {
    i64::try_from(i128::from(a.ticks()) + i128::from(b.ticks()))
        .ok()
        .map(Time)
}
fn difference(a: Time, b: Time) -> Option<Time> {
    i64::try_from(i128::from(a.ticks()) - i128::from(b.ticks()))
        .ok()
        .map(Time)
}

fn time_field(ui: &mut Ui, label: &str, value: &mut Time) -> bool {
    let mut milliseconds = value.ticks() as f64 / 705_600.0;
    let response = ui.add(DragValue::new(&mut milliseconds).speed(1.0).suffix(" ms"));
    accessible_name(&response, label);
    if response.changed() && milliseconds.is_finite() {
        let ticks = (milliseconds * 705_600.0).round();
        if ticks >= i64::MIN as f64 && ticks < i64::MAX as f64 {
            *value = Time(ticks as i64);
            return true;
        }
    }
    false
}

fn preset_key(preset: Preset) -> &'static str {
    match preset {
        Preset::PictureInPicture => "timed-layout-pip",
        Preset::SideBySide => "timed-layout-side-by-side",
        Preset::TopBottom => "timed-layout-top-bottom",
        Preset::ScreenOnly => "timed-layout-screen-only",
        Preset::CameraOnly => "timed-layout-camera-only",
    }
}

fn choice<T: Copy + PartialEq>(
    ui: &mut Ui,
    key: &str,
    value: &mut T,
    values: &[(T, &str)],
) -> bool {
    let before = *value;
    let text = values
        .iter()
        .find(|(v, _)| v == value)
        .map_or("", |(_, k)| *k);
    ui.horizontal(|ui| {
        ui.label(tr(key));
        let response = ComboBox::from_id_salt(key)
            .selected_text(tr(text))
            .show_choices(ui, |ui| {
                for &(v, k) in values {
                    ui.selectable_value(value, v, tr(k));
                }
            });
        accessible_name(&response.response, &tr(key));
    });
    before != *value
}

fn pair_label(app: &EditorApp, id: ClipId) -> String {
    let Some(at) = app.project().timeline.find(id) else {
        return id.0.to_string();
    };
    let clip = &app.project().timeline.tracks[at.track].clips[at.index];
    let name = clip
        .name
        .as_deref()
        .or_else(|| {
            clip.source
                .media_id()
                .and_then(|id| app.project().media(id))
                .map(|item| item.name.as_str())
        })
        .unwrap_or("");
    format!(
        "{} / {} / {}",
        name,
        ct_i18n::tr!("timeline-track", index = (at.track + 1) as i64),
        clip.start.clock()
    )
}

pub fn show_window(app: &mut EditorApp, ctx: &Context) {
    if !app.timed_layout_review.open {
        return;
    }
    super::update(app);
    let can_apply = super::can_apply(app);
    let mut review = std::mem::take(&mut app.timed_layout_review);
    let mut open = true;
    let mut intent = Intent::default();
    egui::Window::new(tr("timed-layout-title"))
        .id(egui::Id::new("timed-layout-review"))
        .default_width(620.0)
        .open(&mut open)
        .vscroll(true)
        .show_mirrored(ctx, |ui| {
            ui.label(tr("timed-layout-help"));
            let previous_roles = (review.screen, review.camera);
            for id in app.state.selection.clone() {
                let label = pair_label(app, id);
                let response = ui.label(&label);
                if ui.is_rect_visible(response.rect) && app.fonts.needs_cjk_for_text(&label) {
                    app.fonts
                        .ensure_cjk(ui.ctx(), app.settings.effective_language());
                }
                ui.horizontal_wrapped(|ui| {
                    for (slot, key) in [
                        (&mut review.screen, "timed-layout-screen"),
                        (&mut review.camera, "timed-layout-camera"),
                    ] {
                        let response = ui.selectable_label(*slot == Some(id), tr(key));
                        accessible_name(&response, &format!("{}: {label}", tr(key)));
                        if response.clicked() {
                            *slot = Some(id);
                        }
                    }
                });
            }
            if previous_roles != (review.screen, review.camera) {
                review.draft = None;
                review.error = None;
                review.conflict = false;
                review.offer_screen_only = false;
            }
            let roles = review
                .screen
                .zip(review.camera)
                .is_some_and(|(s, c)| pair_selected(app, s, c));
            intent.review = ui
                .add_enabled(roles, egui::Button::new(tr("timed-layout-review")))
                .clicked();
            if roles && review.offer_screen_only {
                ui.label(tr("timed-layout-camera-missing"));
                intent.screen_only = ui.button(tr("timed-layout-review-screen-only")).clicked();
            }
            if review.stale {
                ui.label(tr("timed-layout-stale"));
            }
            let mut changed = false;
            if review
                .draft
                .as_ref()
                .is_some_and(Draft::screen_only_fallback)
            {
                ui.label(tr("timed-layout-screen-only-help"));
            }
            if let Some(draft) = &mut review.draft
                && !draft.screen_only_fallback()
            {
                ui.separator();
                ui.add_enabled_ui(!review.stale, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(tr("timed-layout-start"));
                        changed |=
                            time_field(ui, &tr("timed-layout-start"), &mut draft.request.begin);
                        if let Some(mut end) =
                            sum(draft.request.begin, draft.request.sequence.duration)
                        {
                            ui.label(tr("timed-layout-end"));
                            if time_field(ui, &tr("timed-layout-end"), &mut end)
                                && let Some(duration) = difference(end, draft.request.begin)
                            {
                                draft.request.sequence.duration = duration;
                                changed = true;
                            }
                        }
                    });
                    let local = difference(app.state.playhead, draft.request.begin);
                    let can_add = local
                        .is_some_and(|t| t >= Time::ZERO && t < draft.request.sequence.duration)
                        && draft.request.sequence.segments.len() < MAX_SEGMENTS;
                    if ui
                        .add_enabled(can_add, egui::Button::new(tr("timed-layout-add")))
                        .clicked()
                        && let Some(local) = local
                    {
                        draft.time = app.state.playhead;
                        if let Some(index) = draft
                            .request
                            .sequence
                            .segments
                            .iter()
                            .position(|segment| segment.start == local)
                        {
                            draft.selected = index;
                        } else {
                            draft.request.sequence.segments.push(Segment {
                                start: local,
                                preset: Preset::PictureInPicture,
                                transition: Time::from_millis(300),
                                easing: Easing::EaseInOut,
                            });
                            draft
                                .request
                                .sequence
                                .segments
                                .sort_by_key(|segment| segment.start);
                            draft.selected = draft
                                .request
                                .sequence
                                .segments
                                .iter()
                                .position(|segment| segment.start == local)
                                .unwrap();
                            changed = true;
                        }
                    }
                    ui.label(tr("timed-layout-segments"));
                    for (index, segment) in draft.request.sequence.segments.iter().enumerate() {
                        let label = format!(
                            "{}: {}",
                            sum(draft.request.begin, segment.start)
                                .map_or_else(|| "?".to_owned(), |time| time.clock()),
                            tr(preset_key(segment.preset))
                        );
                        if ui
                            .selectable_label(draft.selected == index, label)
                            .clicked()
                        {
                            draft.selected = index;
                        }
                    }
                    draft.selected = draft
                        .selected
                        .min(draft.request.sequence.segments.len().saturating_sub(1));
                    let index = draft.selected;
                    let end = draft
                        .request
                        .sequence
                        .segments
                        .get(index + 1)
                        .map_or(draft.request.sequence.duration, |s| s.start);
                    if let Some(segment) = draft.request.sequence.segments.get_mut(index) {
                        ui.push_id(index, |ui| {
                            if index > 0
                                && let Some(mut at) = sum(draft.request.begin, segment.start)
                            {
                                ui.horizontal(|ui| {
                                    ui.label(tr("timed-layout-boundary"));
                                    if time_field(ui, &tr("timed-layout-boundary"), &mut at)
                                        && let Some(value) = difference(at, draft.request.begin)
                                    {
                                        segment.start = value;
                                        changed = true;
                                    }
                                });
                            }
                            changed |= choice(
                                ui,
                                "timed-layout-preset",
                                &mut segment.preset,
                                &Preset::ALL.map(|preset| (preset, preset_key(preset))),
                            );
                            ui.add_enabled_ui(index > 0, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(tr("timed-layout-transition"));
                                    changed |= time_field(
                                        ui,
                                        &tr("timed-layout-transition"),
                                        &mut segment.transition,
                                    );
                                });
                                changed |= crate::ui::behaviors::easing(
                                    ui,
                                    &mut segment.easing,
                                    "transition-easing",
                                );
                            });
                            if i128::from(segment.transition.ticks())
                                > (i128::from(end.ticks()) - i128::from(segment.start.ticks()) - 1)
                                    .max(0)
                            {
                                ui.label(tr("timed-layout-limited"));
                            }
                        });
                    }
                    if ui
                        .add_enabled(index > 0, egui::Button::new(tr("batch-remove")))
                        .clicked()
                    {
                        draft.request.sequence.segments.remove(index);
                        draft.selected = index - 1;
                        changed = true;
                    }
                    let options = &mut draft.request.sequence.options;
                    changed |= choice(
                        ui,
                        "timed-layout-aspect",
                        &mut options.aspect,
                        &[
                            (Aspect::Canvas, "timed-layout-aspect-canvas"),
                            (Aspect::Landscape, "quick-layout-landscape"),
                            (Aspect::Portrait, "quick-layout-portrait"),
                            (Aspect::Square, "quick-layout-square"),
                        ],
                    );
                    let response = ui.add(
                        egui::Slider::new(&mut options.padding, 0.0..=0.2)
                            .text(tr("quick-layout-padding")),
                    );
                    changed |= response.changed();
                    changed |= choice(
                        ui,
                        "quick-layout-camera",
                        &mut options.camera_shape,
                        &[
                            (CameraShape::Preserve, "timed-layout-preserve"),
                            (CameraShape::Rectangle, "quick-layout-camera-rectangle"),
                            (CameraShape::Rounded, "timed-layout-rounded"),
                            (CameraShape::Circle, "quick-layout-camera-circle"),
                        ],
                    );
                    ui.label(tr("timed-layout-shape-whole"));
                    for (key, offset, crop) in [
                        (
                            "timed-layout-screen",
                            &mut options.screen_offset,
                            &mut options.screen_crop,
                        ),
                        (
                            "timed-layout-camera",
                            &mut options.camera_offset,
                            &mut options.camera_crop,
                        ),
                    ] {
                        ui.push_id(key, |ui| {
                            ui.collapsing(
                                format!("{} / {}", tr(key), tr("timed-layout-overrides")),
                                |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(tr("timed-layout-position"));
                                        for (axis, value) in ["X", "Y"].into_iter().zip(offset) {
                                            let response = ui.add(
                                                DragValue::new(value)
                                                    .speed(0.005)
                                                    .range(-2.0..=2.0)
                                                    .prefix(format!("{axis} ")),
                                            );
                                            accessible_name(
                                                &response,
                                                &format!(
                                                    "{} {} {axis}",
                                                    tr(key),
                                                    tr("timed-layout-position")
                                                ),
                                            );
                                            changed |= response.changed();
                                        }
                                    });
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(tr("prop-crop"));
                                        for (label, value) in [
                                            "prop-crop-left",
                                            "prop-crop-top",
                                            "prop-crop-right",
                                            "prop-crop-bottom",
                                        ]
                                        .into_iter()
                                        .zip(crop)
                                        {
                                            ui.label(tr(label));
                                            let response = ui.add(
                                                DragValue::new(value)
                                                    .speed(0.005)
                                                    .range(0.0..=0.95),
                                            );
                                            accessible_name(
                                                &response,
                                                &format!("{} {}", tr(key), tr(label)),
                                            );
                                            changed |= response.changed();
                                        }
                                    });
                                },
                            );
                        });
                    }
                });
            }
            if changed {
                rebuild(&mut review);
            }
            if let Some(error) = &review.error {
                ui.label(error);
            }
            if review.conflict || review.offer_screen_only {
                ui.label(tr("timed-layout-detach-help"));
                intent.detach = ui.button(tr("timed-layout-detach")).clicked();
            }
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                let prepared = can_apply
                    && !changed
                    && !review.stale
                    && review
                        .draft
                        .as_ref()
                        .is_some_and(|draft| draft.candidate.is_some());
                intent.preview = ui
                    .add_enabled(prepared, egui::Button::new(tr("timed-layout-preview")))
                    .clicked();
                intent.apply = ui
                    .add_enabled(prepared, egui::Button::new(tr("prefs-apply")))
                    .clicked();
                intent.close = ui.button(tr("prefs-close")).clicked();
            });
            if let Some(draft) = &mut review.draft {
                ui.horizontal(|ui| {
                    ui.label(tr("timed-layout-preview-time"));
                    if time_field(ui, &tr("timed-layout-preview-time"), &mut draft.time)
                        && let Some(end) = sum(draft.request.begin, draft.request.sequence.duration)
                        && let Some(last) = end.ticks().checked_sub(1).map(Time)
                        && last >= draft.request.begin
                    {
                        draft.time = draft.time.clamp(draft.request.begin, last);
                    }
                });
                if let Some(preview) = &mut draft.preview {
                    preview.show(ui, app, draft.time);
                }
            }
        });
    app.timed_layout_review = review;
    if !open || intent.close {
        close(app);
    } else if intent.review {
        review_pair(app, false);
    } else if intent.screen_only {
        review_pair(app, true);
    } else if intent.detach {
        detach(app);
    } else if intent.apply {
        apply(app);
    } else if intent.preview {
        activate_preview(app, ctx);
    }
}
