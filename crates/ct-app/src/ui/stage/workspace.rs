//! Workspace-only gestures and guides. These never enter project history.
use super::view::{PanDrag, View};
use crate::{app::EditorApp, theme::brand, ui::canvas::CanvasMode};
use egui::{Color32, CursorIcon, PointerButton, Response, Stroke, StrokeKind, Ui};

pub(super) fn pan(ui: &Ui, app: &mut EditorApp, response: &Response, view: View) -> bool {
    let hand = app.state.canvas.mode == CanvasMode::Pan;
    let middle_pressed = response.contains_pointer()
        && ui.input(|i| i.pointer.button_pressed(PointerButton::Middle));
    let primary_drag = hand && response.drag_started_by(PointerButton::Primary);
    if (middle_pressed || primary_drag)
        && app.state.canvas.drag.is_none()
        && app.state.canvas.crop_drag.is_none()
        && let Some(start) = ui.input(|i| i.pointer.press_origin())
    {
        app.finish_live_edit();
        app.state.canvas.pan_drag = Some(PanDrag {
            start,
            base: app.state.canvas.pan,
            button: if middle_pressed {
                PointerButton::Middle
            } else {
                PointerButton::Primary
            },
        });
    }
    let active = app.state.canvas.pan_drag;
    if let Some(drag) = active {
        if let Some(pointer) = ui.input(|i| i.pointer.interact_pos()) {
            app.state.canvas.pan = view.pan_after(drag.base, pointer - drag.start);
        }
        if !ui.input(|i| i.pointer.button_down(drag.button)) {
            app.state.canvas.pan_drag = None;
        }
    }
    if (hand && response.hovered()) || active.is_some() {
        ui.ctx().set_cursor_icon(if active.is_some() {
            CursorIcon::Grabbing
        } else {
            CursorIcon::Grab
        });
    }
    hand || active.is_some()
}

pub(super) fn guides(ui: &Ui, app: &EditorApp, view: View) {
    let painter = ui
        .painter()
        .with_clip_rect(ui.clip_rect().intersect(view.rect));
    if app.state.canvas.safe_areas {
        for margin in [0.05, 0.10] {
            let rect = view.rect.shrink2(view.rect.size() * margin);
            painter.rect_stroke(
                rect,
                0,
                Stroke::new(1.0, Color32::from_white_alpha(165)),
                StrokeKind::Inside,
            );
        }
    }
    let [x, y] = app.state.canvas.guides;
    if let Some(x) = x {
        painter.vline(
            view.to_screen([x, 0.0]).x,
            view.rect.y_range(),
            Stroke::new(1.0, brand::ACCENT_HOVER),
        );
    }
    if let Some(y) = y {
        painter.hline(
            view.rect.x_range(),
            view.to_screen([0.0, y]).y,
            Stroke::new(1.0, brand::ACCENT_HOVER),
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::app::tests::{app, harness};
    use crate::ui::{
        behaviors::BehaviorPreset,
        canvas::{CanvasMode, set_mode},
    };
    use ct_model::{
        Clip, ClipSource, Time,
        behavior::{BehaviorKind, BehaviorPhase},
    };

    #[test]
    fn pan_mode_keeps_canvas_behavior_drops_and_their_single_undo() {
        let mut h = harness();
        let id = app(&mut h)
            .edit("Fixture", |p| {
                p.timeline.insert_clip(
                    0,
                    Clip::new(
                        Time::ZERO,
                        Time::from_seconds(4.0),
                        ClipSource::Color([20, 40, 60, 255]),
                        Time::ZERO,
                        None,
                    ),
                )
            })
            .unwrap();
        set_mode(app(&mut h), CanvasMode::Pan);
        h.run_steps(2);
        let before = app(&mut h).root_project().clone();
        let undo = app(&mut h).doc.editor.undo_id();
        let target = app(&mut h).state.canvas.last_view.center();
        h.drag_at(egui::pos2(110.0, 130.0));
        h.step();
        egui::DragAndDrop::set_payload(
            &h.ctx,
            BehaviorPreset {
                kind: BehaviorKind::Pulse,
                phase: BehaviorPhase::During,
            },
        );
        h.hover_at(target);
        h.step();
        h.drop_at(target);
        h.run_steps(2);
        assert_eq!(
            app(&mut h)
                .project()
                .timeline
                .clip(id)
                .unwrap()
                .transform
                .behaviors
                .len(),
            1
        );
        assert_eq!(app(&mut h).state.canvas.mode, CanvasMode::Pan);
        app(&mut h).doc.editor.undo();
        assert_eq!(app(&mut h).root_project(), &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    }
}
