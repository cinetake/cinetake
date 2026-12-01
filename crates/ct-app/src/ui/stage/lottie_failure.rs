//! Inert new-format failure view, preserving existing canvas gesture ownership.
use super::{StageDrag, crop_ui, editable_clip};
use crate::{app::EditorApp, ui::motion_canvas::MotionEdit};
use ct_model::Time;
use egui::{PointerButton, Response, Ui};

pub(super) fn settle_owned_gesture(ui: &Ui, app: &mut EditorApp, response: &Response, time: Time) {
    app.state.canvas.guides = [None; 2];
    app.state.canvas.region_shown = false;
    // Same invalid-target cleanup as the ordinary stage. The error itself never
    // finishes an existing gesture or clears its ownership while held.
    if app.state.canvas.drag.is_some_and(|drag| {
        let id = match drag {
            StageDrag::Move { clip, .. }
            | StageDrag::Scale { clip, .. }
            | StageDrag::Rotate { clip, .. }
            | StageDrag::Region { clip, .. } => clip,
        };
        !editable_clip(app, id)
    }) {
        app.state.canvas.drag = None;
        app.finish_live_edit();
    }
    if app.state.canvas.crop_drag.is_some()
        && crop_ui::selected(app)
            .filter(|id| app.project().timeline.clip(*id).unwrap().contains(time))
            .is_none()
    {
        app.state.canvas.crop_drag = None;
        app.finish_live_edit();
    }
    if !ui.input(|input| input.pointer.button_released(PointerButton::Primary)) {
        return;
    }
    // Stage/crop have explicit existing owner state. Do not finish a TextEdit
    // just because a release happened over the inert error surface.
    let mut finish = app.state.canvas.drag.take().is_some();
    finish |= app.state.canvas.crop_drag.take().is_some();
    let stopped = ui.ctx().drag_stopped_id();
    if let Some(mode) = app.state.canvas.motion_edit {
        let owned = match mode {
            MotionEdit::Draw(_) => stopped == Some(response.id),
            MotionEdit::Path(id) => app
                .project()
                .timeline
                .clip(id)
                .and_then(|clip| clip.transform.motion_path.as_ref())
                .is_some_and(|path| {
                    (0..path.points.len())
                        .any(|index| stopped == Some(ui.id().with(("motion-node", index))))
                }),
            MotionEdit::Corners(_) => {
                (0_usize..4).any(|index| stopped == Some(ui.id().with(("corner", index))))
            }
        };
        if owned {
            finish = true;
            if let MotionEdit::Draw(id) = mode {
                app.state.canvas.motion_edit = Some(MotionEdit::Path(id));
            }
        }
    }
    if let Some(cursor) = app.state.canvas.cursor_edit
        && stopped == Some(ui.id().with(("cursor-handle", cursor.selected.ticks())))
    {
        finish = true;
    }
    if finish {
        app.finish_live_edit();
    }
}
