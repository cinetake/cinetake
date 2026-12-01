//! Explicit UI selection through the existing enabled-session authority.
use super::*;
use ct_model::ClipId;

impl Session {
    pub(super) fn select_clips(
        &self,
        app: &mut EditorApp,
        ctx: &Context,
        document: Option<&DocumentRef>,
        clips: &[U64],
    ) -> Result<Outcome, Failure> {
        self.fresh(app, document)?;
        automation_mutation_ready(app)?;
        if self.files.busy() || self.inputs.busy() || ctx.egui_wants_keyboard_input() {
            return Err(Failure::new(
                Code::Busy,
                "finish the active operation first",
            ));
        }
        if clips.len() > MAX_EDIT_CLIPS
            || clips
                .iter()
                .enumerate()
                .any(|(index, id)| clips[..index].contains(id))
        {
            return Err(Failure::new(
                Code::InvalidRequest,
                "clip selection must contain at most 64 unique IDs",
            ));
        }
        let timeline = &app.project().timeline;
        for id in clips {
            let mut matching = timeline
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .filter(|clip| clip.id.0 == id.0);
            if matching.next().is_none() {
                return Err(Failure::new(
                    Code::NotFound,
                    "a selected clip is absent from the focused timeline",
                ));
            }
            if matching.next().is_some() {
                return Err(Failure::new(
                    Code::InvalidEdit,
                    "a selected clip identity is ambiguous",
                ));
            }
            // Ordinary UI selection includes local locked content for inspection.
            // Focused/ancestor locks still refuse through automation_mutation_ready above.
        }
        let ids = clips.iter().map(|id| ClipId(id.0)).collect::<Vec<_>>();
        let changed = app.state.selection != ids || app.state.timeline.captions.selected.is_some();
        if changed {
            crate::ui::captions::select(app, None);
            // Preserve supplied order and actual transition hooks; no expansion,
            // history, seek or explicit range edit. Owned preview teardown remains
            // the same as ordinary UI selection and may restore its prior range.
            app.set_selection(ids);
            ctx.request_repaint();
        }
        Ok(Outcome::SelectionChanged {
            document: self.document_ref(app),
            changed,
        })
    }
}

#[cfg(test)]
#[path = "select_clips/tests.rs"]
mod tests;
