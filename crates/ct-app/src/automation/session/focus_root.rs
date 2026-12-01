//! Explicit ordinary return to root, never a raw focus setter or model edit.
use super::*;

impl Session {
    pub(super) fn focus_root(
        &mut self,
        app: &mut EditorApp,
        ctx: &Context,
        document: Option<&DocumentRef>,
    ) -> Result<Outcome, Failure> {
        self.fresh(app, document)?;
        automation_mutation_ready(app)?;
        if self.files.busy() || self.inputs.busy() || ctx.egui_wants_keyboard_input() {
            return Err(Failure::new(
                Code::Busy,
                "finish the active operation first",
            ));
        }
        if app.doc.editor.path().is_empty() {
            return Ok(Outcome::FocusChanged {
                document: self.document_ref(app),
                changed: false,
            });
        }
        // Root-approved destination preflight: ordinary groups::sync reads end().
        if matches!(
            super::timeline_end::inspect(&app.root_project().timeline),
            TimelineEndInfo::Invalid {}
        ) {
            return Err(Failure::new(
                Code::InvalidEdit,
                "the root timeline end is unrepresentable",
            ));
        }
        // Admission above refuses live edits and locked child scopes too. The
        // shared UI route owns local-view restoration, pause and source revocation.
        crate::ui::groups::navigate(app, Vec::new());
        self.approved(app)?;
        if !app.doc.editor.path().is_empty() {
            return Err(Failure::new(
                Code::Busy,
                "ordinary root navigation is unavailable",
            ));
        }
        ctx.request_repaint();
        Ok(Outcome::FocusChanged {
            document: self.document_ref(app),
            changed: true,
        })
    }
}

#[cfg(test)]
#[path = "focus_root/tests.rs"]
mod tests;
