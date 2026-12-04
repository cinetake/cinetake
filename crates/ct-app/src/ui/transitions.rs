//! Transitions drawer and the transition rows of the clip properties.

use crate::ui::direction::GridExt as _;
use crate::ui::widgets::ComboBoxExt as _;
use ct_i18n::tr;
use ct_model::animation::Easing;
use ct_model::transition::{
    DEFAULT_TRANSITION, Direction, Role, Transition, TransitionEffect, TransitionKind,
};
use ct_model::{Clip, ClipId, Edge, Time};
use egui::{
    Color32, ComboBox, DragValue, Pos2, Rect, Response, RichText, Sense, StrokeKind, Ui, vec2,
};
use egui_phosphor::regular as icon;

use crate::app::EditorApp;
use crate::theme::{Palette, brand};
pub mod commands;

/// Drawer settings applied to new transitions.
#[derive(Debug, Clone, Copy)]
pub struct TransitionsState {
    pub direction: Direction,
    /// Seconds.
    pub duration: f32,
    pub easing: Option<Easing>,
}

impl Default for TransitionsState {
    fn default() -> Self {
        Self {
            direction: Direction::Left,
            duration: DEFAULT_TRANSITION.as_seconds() as f32,
            easing: None,
        }
    }
}

impl TransitionsState {
    pub fn transition(&self, kind: TransitionKind) -> Transition {
        Transition {
            kind: kind.with_direction(self.direction),
            duration: Time::from_seconds(self.duration as f64),
            easing: self.easing,
        }
    }
}

/// Dragged from the drawer onto a clip edge in the timeline.
#[derive(Debug, Clone, Copy)]
pub struct TransitionPayload(pub TransitionKind);

pub fn kind_label(kind: TransitionKind) -> &'static str {
    match kind {
        TransitionKind::Fade => "transition-fade",
        TransitionKind::FadeThroughBlack => "transition-fade-black",
        TransitionKind::FadeThroughWhite => "transition-fade-white",
        TransitionKind::Slide(_) => "transition-slide",
        TransitionKind::Push(_) => "transition-push",
        TransitionKind::Wipe(_) => "transition-wipe",
        TransitionKind::Zoom => "transition-zoom",
        TransitionKind::Iris => "transition-iris",
        TransitionKind::Blur => "transition-blur",
        TransitionKind::Cube(_) => "transition-cube",
        TransitionKind::PageFlip(_) => "transition-page-flip",
    }
}

fn direction_icon(d: Direction) -> &'static str {
    match d {
        Direction::Left => icon::ARROW_LEFT,
        Direction::Right => icon::ARROW_RIGHT,
        Direction::Up => icon::ARROW_UP,
        Direction::Down => icon::ARROW_DOWN,
    }
}

fn direction_label(d: Direction) -> &'static str {
    match d {
        Direction::Left => "direction-left",
        Direction::Right => "direction-right",
        Direction::Up => "direction-up",
        Direction::Down => "direction-down",
    }
}

pub fn show(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    ui.label(
        RichText::new(tr("transitions-hint"))
            .small()
            .color(palette.text_weak),
    );
    ui.add_space(6.0);
    let state = &mut app.state.transitions;
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("transitions-direction")).color(palette.text_weak));
        for d in Direction::ALL {
            let response = ui.selectable_value(&mut state.direction, d, direction_icon(d));
            super::widgets::accessible_name(&response, &tr(direction_label(d)));
            response.on_hover_text(tr(direction_label(d)));
        }
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("transitions-duration")).color(palette.text_weak));
        ui.add(
            DragValue::new(&mut state.duration)
                .range(0.1..=10.0)
                .speed(0.02)
                .suffix(tr("transition-seconds"))
                .max_decimals(2),
        );
    });
    easing_editor(ui, &mut state.easing, "new_transition_easing");
    ui.add_space(8.0);

    let direction = app.state.transitions.direction;
    egui::ScrollArea::vertical().show(ui, |ui| {
        let gap = 8.0;
        let width = ((ui.available_width() - gap) / 2.0).floor();
        let size = vec2(width, (width * 0.56 + 20.0).round());
        for pair in TransitionKind::ALL.chunks(2) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for kind in pair {
                    let kind = kind.with_direction(direction);
                    let response = tile(ui, kind, size, palette);
                    if response.drag_started() {
                        response.dnd_set_drag_payload(TransitionPayload(kind));
                    }
                    if response.clicked() {
                        app.add_transition_to_selection(kind);
                    }
                }
            });
            ui.add_space(gap);
        }
    });
}

fn tile(ui: &mut Ui, kind: TransitionKind, size: egui::Vec2, palette: &Palette) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            ui.is_enabled(),
            tr(kind_label(kind)),
        )
    });
    super::widgets::accessible_name(&response, &tr(kind_label(kind)));
    let response = response.on_hover_cursor(egui::CursorIcon::Grab);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let painter = ui.painter_at(rect);
    let hovered = response.hovered();
    painter.rect_filled(rect, 6, palette.tab_hover);
    let screen = Rect::from_min_size(
        rect.min + vec2(6.0, 6.0),
        vec2(rect.width() - 12.0, rect.height() - 32.0),
    );
    // Animated while hovered, otherwise frozen at a telling moment.
    let p = if hovered {
        ui.ctx().request_repaint();
        let t = ui.input(|i| i.time) % 2.2;
        ((t - 0.3) / 1.6).clamp(0.0, 1.0) as f32
    } else {
        0.35
    };
    preview(&painter.with_clip_rect(screen), screen, kind, p);
    painter.text(
        rect.center_bottom() - vec2(0.0, 13.0),
        egui::Align2::CENTER_CENTER,
        tr(kind_label(kind)),
        egui::FontId::proportional(12.0),
        palette.text,
    );
    let stroke = if hovered {
        egui::Stroke::new(1.5, brand::ACCENT_HOVER)
    } else {
        egui::Stroke::new(1.0, palette.border)
    };
    painter.rect_stroke(rect, 6, stroke, StrokeKind::Inside);
    response
}

/// Two stand-in clips ("A" outgoing, "B" incoming) drawn with the real transition maths.
fn preview(painter: &egui::Painter, screen: Rect, kind: TransitionKind, p: f32) {
    painter.rect_filled(screen, 3, Color32::BLACK);
    let a = (
        Color32::from_rgb(0x3E, 0x6F, 0xD8),
        "A",
        kind.effect(Role::Outgoing, p, true),
    );
    let b = (
        Color32::from_rgb(0xE0, 0x8A, 0x2E),
        "B",
        kind.effect(Role::Incoming, p, true),
    );
    let order = if kind.outgoing_on_top() {
        [b, a]
    } else {
        [a, b]
    };
    for (color, label, fx) in order {
        draw_effect(painter, screen, color, label, &fx);
    }
}

fn draw_effect(
    painter: &egui::Painter,
    screen: Rect,
    color: Color32,
    label: &str,
    fx: &TransitionEffect,
) {
    if let Some(picture) = fx.picture {
        let frame = picture.frame();
        if frame.opacity <= 0.0 {
            return;
        }
        let color = color.gamma_multiply(frame.opacity * (1.0 - frame.shade));
        if let Some(points) = frame.quad {
            let points =
                points.map(|[x, y]| screen.min + vec2(x * screen.width(), y * screen.height()));
            painter.add(egui::Shape::convex_polygon(
                points.to_vec(),
                color,
                egui::Stroke::NONE,
            ));
        } else if let Some(radius) = frame.iris {
            if frame.iris_inverted {
                // The incoming thumbnail covers this circle in the next draw.
                painter.rect_filled(screen, 0, color);
            } else {
                painter.circle_filled(
                    screen.center(),
                    screen.size().length() * radius / 2.0,
                    color,
                );
            }
        } else {
            painter.rect_filled(screen, 0, color);
        }
        return;
    }
    if fx.opacity <= 0.0 {
        return;
    }
    let size = screen.size() * fx.scale;
    let center = screen.center()
        + vec2(
            fx.offset[0] * screen.width(),
            fx.offset[1] * screen.height(),
        );
    let full = Rect::from_center_size(center, size);
    let [l, t, r, b] = fx.crop;
    let visible = Rect::from_min_max(
        Pos2::new(
            full.left() + l * full.width(),
            full.top() + t * full.height(),
        ),
        Pos2::new(
            full.right() - r * full.width(),
            full.bottom() - b * full.height(),
        ),
    );
    if visible.width() <= 0.0 || visible.height() <= 0.0 {
        return;
    }
    let mix = |c: u8, target: f32| (c as f32 + (target * 255.0 - c as f32) * fx.fade[3]) as u8;
    let fill = Color32::from_rgba_unmultiplied(
        mix(color.r(), fx.fade[0]),
        mix(color.g(), fx.fade[1]),
        mix(color.b(), fx.fade[2]),
        (fx.opacity * 255.0) as u8,
    );
    painter.rect_filled(visible, 2, fill);
    let text = Color32::from_white_alpha((fx.opacity * (1.0 - fx.fade[3]) * 230.0) as u8);
    painter
        .with_clip_rect(visible.intersect(painter.clip_rect()))
        .text(
            full.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional((full.height() * 0.45).clamp(8.0, 40.0)),
            text,
        );
}

/// "Transitions" rows in the clip properties: kind, direction and length per edge.
pub fn properties(ui: &mut Ui, app: &mut EditorApp, id: ClipId, clip: &Clip, palette: &Palette) {
    egui::Grid::new(("clip_transitions", id))
        .num_columns(2)
        .spacing([8.0, 6.0])
        .show_in_direction(ui, |ui| {
            for (edge, label, current) in [
                (Edge::Start, "transitions-start", clip.transitions.start),
                (Edge::End, "transitions-end", clip.transitions.end),
            ] {
                crate::ui::direction::cells(
                    ui,
                    |ui| {
                        ui.label(RichText::new(tr(label)).color(palette.text_weak));
                    },
                    |ui| {
                        ui.horizontal(|ui| {
                            let mut chosen: Option<Option<Transition>> = None;
                            let selected = current
                                .map_or_else(|| tr("transition-none"), |t| tr(kind_label(t.kind)));
                            let kind_response = ComboBox::from_id_salt((label, id))
                                .width(120.0)
                                .selected_text(selected)
                                .show_choices(ui, |ui| {
                                    if ui
                                        .selectable_label(current.is_none(), tr("transition-none"))
                                        .clicked()
                                    {
                                        commands::Command::Remove(edge).execute(app);
                                    }
                                    for kind in TransitionKind::ALL {
                                        let is = current.is_some_and(|t| t.kind.same_family(kind));
                                        if ui.selectable_label(is, tr(kind_label(kind))).clicked() {
                                            commands::Command::Kind(edge, kind).execute(app);
                                        }
                                    }
                                })
                                .response;
                            super::widgets::accessible_name(
                                &kind_response,
                                &tr(if edge == Edge::Start {
                                    "palette-transition-start-title"
                                } else {
                                    "palette-transition-end-title"
                                }),
                            );
                            if let Some(t) = current {
                                if let Some(direction) = t.kind.direction() {
                                    let response = ComboBox::from_id_salt((label, id, "direction"))
                                        .width(36.0)
                                        .selected_text(direction_icon(direction))
                                        .show_choices(ui, |ui| {
                                            for d in Direction::ALL {
                                                let text = format!(
                                                    "{}  {}",
                                                    direction_icon(d),
                                                    tr(direction_label(d))
                                                );
                                                if ui
                                                    .selectable_label(d == direction, text)
                                                    .clicked()
                                                {
                                                    chosen = Some(Some(Transition {
                                                        kind: t.kind.with_direction(d),
                                                        ..t
                                                    }));
                                                }
                                            }
                                        })
                                        .response;
                                    super::widgets::accessible_name(
                                        &response,
                                        &tr("transitions-direction"),
                                    );
                                }
                                let mut seconds = t.duration.as_seconds() as f32;
                                if ui
                                    .add(
                                        DragValue::new(&mut seconds)
                                            .range(0.05..=30.0)
                                            .speed(0.02)
                                            .suffix(tr("transition-seconds"))
                                            .max_decimals(2),
                                    )
                                    .changed()
                                {
                                    // Dragging the length is one undo step.
                                    let transition = Transition {
                                        duration: Time::from_seconds(seconds as f64),
                                        ..t
                                    };
                                    app.edit_project_live("Change transition", |p| {
                                        p.timeline.set_transition(id, edge, Some(transition))
                                    });
                                }
                            }
                            if let Some(transition) = chosen {
                                app.finish_live_edit();
                                app.edit("Change transition", |p| {
                                    p.timeline.set_transition(id, edge, transition)
                                });
                            }
                        });
                    },
                );
                if let Some(transition) = current {
                    crate::ui::direction::cells(
                        ui,
                        |ui| {
                            ui.label(
                                RichText::new(tr("transition-easing")).color(palette.text_weak),
                            );
                        },
                        |ui| {
                            let mut easing = transition.easing;
                            if easing_editor(ui, &mut easing, (label, id, "easing")) {
                                app.finish_live_edit();
                                app.edit("Change transition easing", |project| {
                                    project.timeline.set_transition(
                                        id,
                                        edge,
                                        Some(Transition {
                                            easing,
                                            ..transition
                                        }),
                                    )
                                });
                            }
                        },
                    );
                }
            }
        });
}

fn easing_editor(
    ui: &mut Ui,
    value: &mut Option<Easing>,
    id: impl std::hash::Hash + std::fmt::Debug,
) -> bool {
    let before = *value;
    let label = |easing| {
        tr(match easing {
            None => "transition-easing-default",
            Some(Easing::Linear) => "behavior-linear",
            Some(Easing::EaseIn) => "behavior-ease-in",
            Some(Easing::EaseOut) => "behavior-ease-out",
            Some(Easing::EaseInOut) => "behavior-ease-in-out",
            Some(Easing::Hold) => "behavior-hold",
        })
    };
    let response = ComboBox::from_id_salt(id)
        .selected_text(label(*value))
        .show_choices(ui, |ui| {
            ui.selectable_value(value, None, label(None));
            for easing in Easing::ALL {
                ui.selectable_value(value, Some(easing), label(Some(easing)));
            }
        })
        .response;
    super::widgets::accessible_name(&response, &tr("transition-easing"));
    before != *value
}
