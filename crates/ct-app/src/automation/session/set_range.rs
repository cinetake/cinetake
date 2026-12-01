//! Exact focused UI range only; no playback/model/history/export operation.
use super::*;
use ct_model::Time;

impl Session {
    fn range_ready(
        &self,
        app: &EditorApp,
        ctx: &Context,
        document: Option<&DocumentRef>,
    ) -> Result<(), Failure> {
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
            || app.state.timeline.is_dragging()
            || canvas.motion_edit.is_some()
            || canvas.cursor_edit.is_some()
            || canvas.region_edit.is_some()
            || canvas.drag.is_some()
            || canvas.pan_drag.is_some()
            || canvas.crop_drag.is_some()
        {
            return Err(Failure::new(
                Code::Busy,
                "pause playback and finish the active preview or timeline/canvas operation first",
            ));
        }
        // Read-only independent draft/audition arbitration applies even to equal
        // Set/Clear requests; never revoke or take over another owner here.
        if !app.automation_range_ready() {
            return Err(Failure::new(
                Code::Busy,
                "an isolated review or audition owns the current view",
            ));
        }
        Ok(())
    }
    fn publish_range(
        &self,
        app: &mut EditorApp,
        ctx: &Context,
        range: Option<(Time, Time)>,
    ) -> Outcome {
        let changed = app.state.timeline.range != range;
        if changed {
            app.state.timeline.range = range;
            ctx.request_repaint();
        }
        Outcome::RangeChanged {
            document: self.document_ref(app),
            range: range.map(|(start, end)| InspectionRange {
                start: I64(start.ticks()),
                end: I64(end.ticks()),
            }),
            changed,
        }
    }
    pub(super) fn set_range(
        &mut self,
        app: &mut EditorApp,
        ctx: &Context,
        document: Option<&DocumentRef>,
        start: i64,
        end: i64,
    ) -> Result<Outcome, Failure> {
        self.range_ready(app, ctx, document)?;
        let focused_end = match super::timeline_end::inspect(&app.project().timeline) {
            TimelineEndInfo::Known { time } => time.0,
            TimelineEndInfo::Invalid {} => {
                return Err(Failure::new(
                    Code::InvalidEdit,
                    "the focused timeline end is unrepresentable",
                ));
            }
        };
        if start < 0 || start >= end || end > focused_end {
            return Err(Failure::new(
                Code::InvalidEdit,
                "range requires nonnegative increasing ticks within the focused timeline end",
            ));
        }
        Ok(self.publish_range(app, ctx, Some((Time(start), Time(end)))))
    }
    pub(super) fn clear_range(
        &mut self,
        app: &mut EditorApp,
        ctx: &Context,
        document: Option<&DocumentRef>,
    ) -> Result<Outcome, Failure> {
        self.range_ready(app, ctx, document)?;
        // No end/old-range validation: explicit Clear can retire invalid legacy view state.
        Ok(self.publish_range(app, ctx, None))
    }
}

#[cfg(test)]
#[path = "set_range/tests.rs"]
mod tests;
