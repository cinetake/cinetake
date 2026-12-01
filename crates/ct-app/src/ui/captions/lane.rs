//! Caption timeline lane with one undo step per move or edge trim.

use ct_i18n::tr;
use ct_model::Time;
use ct_model::captions::CaptionId;
use egui::{Align2, CursorIcon, FontId, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2};

use crate::app::EditorApp;
use crate::theme::{Palette, brand};
use crate::ui::tools::Tool;
use crate::ui::widgets::accessible_name;

#[derive(Debug, Clone, Copy)]
pub struct Drag {
    id: CaptionId,
    origin: Pos2,
    start: Time,
    end: Time,
    edge: i8,
}

enum Action {
    Select(CaptionId),
    Drag(Drag),
}

pub fn show(ui: &mut Ui, app: &mut EditorApp, lane: Rect, header: Rect, palette: &Palette) {
    let painter = ui.painter_at(lane);
    painter.rect_filled(lane, 0, palette.panel_raised);
    ui.painter().text(
        header.center(),
        Align2::CENTER_CENTER,
        tr("tool-captions"),
        FontId::proportional(12.0),
        palette.text,
    );
    let lane_response = ui.interact(lane, Id::new("caption_lane"), Sense::click());
    lane_response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tr("cap-lane")));
    accessible_name(&lane_response, &tr("cap-lane"));
    let pps = app.state.timeline.pixels_per_second;
    let scroll = app.state.timeline.scroll_seconds;
    let x = |t: Time| lane.left() + (t.as_seconds() as f32 - scroll) * pps;
    let time = |x: f32| Time::from_seconds(f64::from(((x - lane.left()) / pps + scroll).max(0.0)));
    if lane_response.double_clicked()
        && let Some(point) = lane_response.interact_pointer_pos()
    {
        super::add(app, app.frame_rate().snap_nearest(time(point.x)));
        app.state.active_tool = Tool::Captions;
        app.settings.show_tools = true;
    }
    lane_response.context_menu(|ui| {
        if ui.button(tr("cap-add")).clicked() {
            super::add(app, app.state.playhead);
            ui.close();
        }
    });
    let mut actions = Vec::new();
    let mut needs_cjk = false;
    for cue in &app.project().timeline.captions.cues {
        let rect = Rect::from_min_max(
            pos2(x(cue.start), lane.top() + 4.0),
            pos2(x(cue.end).max(x(cue.start) + 3.0), lane.bottom() - 4.0),
        );
        if !rect.intersects(lane) {
            continue;
        }
        let selected = app.state.timeline.captions.selected == Some(cue.id);
        painter.rect_filled(
            rect,
            4,
            brand::ACCENT.gamma_multiply(if selected { 0.8 } else { 0.45 }),
        );
        if selected {
            painter.rect_stroke(
                rect,
                4,
                Stroke::new(1.5, brand::ACCENT_HOVER),
                StrokeKind::Inside,
            );
        }
        let text_clip = rect.intersect(lane).shrink(3.0);
        let label_painter = painter.with_clip_rect(text_clip);
        let text_rect = label_painter.text(
            rect.left_center() + egui::vec2(5.0, 0.0),
            Align2::LEFT_CENTER,
            cue.text.lines().next().unwrap_or_default(),
            FontId::proportional(11.0),
            palette.text,
        );
        // A long cue can span the viewport while its start-anchored label lies
        // entirely to the left. Observe the actual painted label, not its body.
        let visible_text = text_rect.intersect(label_painter.clip_rect());
        if visible_text.is_positive() && ui.is_rect_visible(visible_text) {
            needs_cjk |= app
                .fonts
                .needs_cjk_for_text(cue.text.lines().next().unwrap_or_default());
        }
        let response = ui.interact(
            rect.intersect(lane),
            Id::new(("caption_cue", cue.id)),
            Sense::click_and_drag(),
        );
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::Button,
                true,
                selected,
                format!("{}: {}", tr("cap-cue"), cue.text),
            )
        });
        accessible_name(&response, &format!("{}: {}", tr("cap-cue"), cue.text));
        if response.clicked() {
            actions.push(Action::Select(cue.id));
        }
        let point = response
            .interact_pointer_pos()
            .or_else(|| ui.input(|i| i.pointer.hover_pos()));
        let edge = point.map_or(0, |p| {
            if p.x <= rect.left() + 7.0 {
                -1
            } else if p.x >= rect.right() - 7.0 {
                1
            } else {
                0
            }
        });
        if response.hovered() {
            ui.ctx().set_cursor_icon(if edge == 0 {
                CursorIcon::Grab
            } else {
                CursorIcon::ResizeHorizontal
            });
        }
        if response.drag_started()
            && let Some(point) = point
        {
            let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(point);
            let edge = if origin.x <= rect.left() + 7.0 {
                -1
            } else if origin.x >= rect.right() - 7.0 {
                1
            } else {
                0
            };
            actions.push(Action::Drag(Drag {
                id: cue.id,
                origin,
                start: cue.start,
                end: cue.end,
                edge,
            }));
        }
    }
    if needs_cjk {
        app.fonts
            .ensure_cjk(ui.ctx(), app.settings.effective_language());
    }
    // Keep draw/hit order while ending the immutable cue borrow before edits.
    // Only interaction scalars are retained, never offscreen caption payloads.
    for action in actions {
        app.finish_live_edit();
        match action {
            Action::Select(id) => {
                super::select(app, Some(id));
                app.state.active_tool = Tool::Captions;
                app.settings.show_tools = true;
            }
            Action::Drag(drag) => {
                super::select(app, Some(drag.id));
                app.state.timeline.captions.drag = Some(drag);
            }
        }
    }
    if let Some(drag) = &app.state.timeline.captions.drag {
        let (id, start, end, edge, origin) =
            (drag.id, drag.start, drag.end, drag.edge, drag.origin);
        if let Some(pointer) = ui.input(|i| i.pointer.interact_pos()) {
            let delta = Time::from_seconds(f64::from((pointer.x - origin.x) / pps));
            let grid = app.frame_rate();
            let snap = |t: Time| grid.snap_nearest(t.max(Time::ZERO));
            let (from, to) = match edge {
                -1 => (snap(start + delta).min(end - Time::from_millis(1)), end),
                1 => (start, snap(end + delta).max(start + Time::from_millis(1))),
                _ => {
                    let from = snap(start + delta);
                    (from, from + end - start)
                }
            };
            app.edit_project_live_from_start(
                Id::new(("caption_drag", id)),
                "Move or trim caption",
                |p| {
                    let cue = p
                        .timeline
                        .captions
                        .cue_mut(id)
                        .ok_or(ct_model::EditError::NotFound)?;
                    let delta = cue.start - from;
                    // Keep retained keys representable after moving the whole cue.
                    let latest = Time(i64::MAX - from.ticks());
                    for curve in cue.visual_curves_mut() {
                        if edge != 0 {
                            curve.shift(delta);
                        }
                        curve.map_times(|time| time.min(latest));
                    }
                    cue.start = from;
                    cue.end = to;
                    p.timeline.captions.sort();
                    Ok(())
                },
            );
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            app.state.timeline.captions.drag = None;
            app.finish_live_edit();
        }
    }
}

#[cfg(test)]
mod typewriter_tests;
