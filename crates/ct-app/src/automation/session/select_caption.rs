//! Explicit current-focus caption selection only, with ordinary guarded reveal transition.
use super::*;
use ct_model::captions::CaptionId;

impl Session {
    pub(super) fn select_caption(
        &mut self,
        app: &mut EditorApp,
        ctx: &Context,
        document: Option<&DocumentRef>,
        caption: SelectionCaption,
    ) -> Result<Outcome, Failure> {
        self.fresh(app, document)?;
        automation_mutation_ready(app)?;
        if self.files.busy() || self.inputs.busy() || ctx.egui_wants_keyboard_input() {
            return Err(Failure::new(
                Code::Busy,
                "finish the active operation first",
            ));
        }
        let canvas = &app.state.canvas;
        if app.state.timeline.is_dragging()
            || canvas.motion_edit.is_some()
            || canvas.cursor_edit.is_some()
            || canvas.region_edit.is_some()
            || canvas.drag.is_some()
            || canvas.pan_drag.is_some()
            || canvas.crop_drag.is_some()
            || !app.automation_range_ready()
        {
            return Err(Failure::new(
                Code::Busy,
                "finish the active playback, preview, review or timeline/canvas operation first",
            ));
        }
        let selected = match caption {
            SelectionCaption::None => None,
            SelectionCaption::Id(id) => {
                if id.0 == 0 {
                    return Err(Failure::new(
                        Code::InvalidEdit,
                        "caption selection requires a positive saved ID",
                    ));
                }
                let mut matching = app
                    .project()
                    .timeline
                    .captions
                    .cues
                    .iter()
                    .filter(|cue| cue.id.0 == id.0);
                let _ = matching.next().ok_or_else(|| {
                    Failure::new(Code::NotFound, "caption is absent from the focused lane")
                })?;
                if matching.next().is_some() {
                    return Err(Failure::new(
                        Code::InvalidEdit,
                        "caption identity is ambiguous in the focused lane",
                    ));
                }
                Some(CaptionId(id.0))
            }
        };
        let changed = app.state.timeline.captions.selected != selected;
        if changed {
            // Existing draft slots are refused by automation_mutation_ready before this
            // transition, so ordinary select never discards a held human draft.
            crate::ui::captions::select(app, selected);
            ctx.request_repaint();
        }
        Ok(Outcome::CaptionSelected {
            document: self.document_ref(app),
            caption,
            changed,
        })
    }
}

#[cfg(test)]
#[path = "select_caption/tests.rs"]
mod tests;
