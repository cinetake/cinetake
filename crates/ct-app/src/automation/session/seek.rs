//! Exact paused focus-local seek, never a model edit or another preview's revocation.
use super::*;
use ct_model::Time;

impl Session {
    pub(super) fn seek(
        &mut self,
        app: &mut EditorApp,
        ctx: &Context,
        document: Option<&DocumentRef>,
        time: i64,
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
        if app.player.is_playing()
            || app.preview.is_some()
            || app.state.preview_time.is_some()
            || canvas.motion_edit.is_some()
            || canvas.cursor_edit.is_some()
            || canvas.region_edit.is_some()
            || canvas.drag.is_some()
            || canvas.pan_drag.is_some()
            || canvas.crop_drag.is_some()
        {
            return Err(Failure::new(
                Code::Busy,
                "pause playback and finish the active preview or canvas operation first",
            ));
        }
        let end = match super::timeline_end::inspect(&app.project().timeline) {
            TimelineEndInfo::Known { time } => time.0,
            TimelineEndInfo::Invalid {} => {
                return Err(Failure::new(
                    Code::InvalidEdit,
                    "the focused timeline end is unrepresentable",
                ));
            }
        };
        if time < 0 || time > end {
            return Err(Failure::new(
                Code::InvalidEdit,
                "seek requires a nonnegative tick within the focused timeline end",
            ));
        }
        let target = Time(time);
        let changed = app.state.playhead != target || app.player.position() != target;
        // The app helper arbitrates isolated draft/audition ownership BEFORE any
        // write, including equal requests; an exact no-op must not call sync_player.
        if !app.automation_seek_paused(target) {
            return Err(Failure::new(
                Code::Busy,
                "an isolated review or audition owns the current view",
            ));
        }
        if changed {
            ctx.request_repaint();
        }
        Ok(Outcome::Seeked {
            document: self.document_ref(app),
            time: I64(time),
            changed,
        })
    }
}

#[cfg(test)]
#[path = "seek/tests.rs"]
mod tests;
