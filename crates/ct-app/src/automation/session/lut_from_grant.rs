//! One retained approved candidate, no file/metadata/parse work in the command.
use super::*;
use ct_model::{ClipId, EditError, Timeline, effects::LutFilter};
fn target(timeline: &Timeline, id: ClipId) -> ct_model::EditResult<(usize, usize)> {
    if id.0 == 0 {
        return Err(EditError::NotFound);
    }
    let mut found = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
    });
    let at = found.next().ok_or(EditError::NotFound)?;
    if found.next().is_some() {
        return Err(EditError::InvalidTime);
    }
    let row = &timeline.tracks[at.0];
    if row.locked {
        return Err(EditError::Locked);
    }
    if !ct_engine::layer_style::has_visual_effects(&row.clips[at.1].source) {
        return Err(EditError::InvalidTime);
    }
    Ok(at)
}
fn failure(error: EditError) -> Failure {
    Failure::new(
        match error {
            EditError::Locked => Code::Locked,
            EditError::NotFound => Code::NotFound,
            _ => Code::InvalidEdit,
        },
        "LUT attachment refused; nothing was applied",
    )
}
impl Session {
    fn lut_admit(
        &self,
        app: &EditorApp,
        ctx: &Context,
        document: Option<&DocumentRef>,
        clip: ClipId,
    ) -> Result<(usize, usize), Failure> {
        self.fresh(app, document)?;
        automation_mutation_ready(app)?;
        if self.files.busy()
            || self.inputs.busy()
            || ctx.egui_wants_keyboard_input()
            || app.state.project_format.is_open()
        {
            return Err(Failure::new(
                Code::Busy,
                "finish the active operation first",
            ));
        }
        if !app.doc.editor.path().is_empty() {
            super::super::focused_scope::admit(
                &app.root_project().timeline,
                app.doc.editor.path(),
                ct_model::Time::ZERO,
            )?;
        }
        target(&app.project().timeline, clip).map_err(failure)
    }
    pub(super) fn lut_from_grant(
        &mut self,
        app: &mut EditorApp,
        ctx: &Context,
        document: Option<&DocumentRef>,
        clip: U64,
        grant: U64,
    ) -> Result<Outcome, Failure> {
        self.lut_admit(app, ctx, document, ClipId(clip.0))?;
        let approved = self
            .inputs
            .lut
            .grant
            .as_ref()
            .filter(|saved| saved.id == grant.0)
            .ok_or_else(|| {
                Failure::new(Code::NotFound, "LUT grant is absent, consumed or expired")
            })?;
        if !approved.stamp.matches(app) {
            return Err(Failure::new(
                Code::StaleDocument,
                "approve the LUT again after document changes",
            ));
        }
        let path = approved.approved.path.clone();
        let stamp = approved.stamp.clone();
        let at = self.lut_admit(app, ctx, document, ClipId(clip.0))?;
        if !stamp.matches(app) {
            return Err(Failure::new(Code::StaleDocument, "LUT approval changed"));
        }
        if app.project().timeline.tracks[at.0].clips[at.1]
            .effects
            .lut
            .as_ref()
            .is_some_and(|saved| saved.path == path)
        {
            self.inputs.lut.consume();
            return Ok(Outcome::ClipLutSet {
                document: self.document_ref(app),
                clip,
                changed: false,
            });
        }
        let before = app.doc.editor.revision();
        app.doc
            .editor
            .apply_edit(&ct_i18n::tr("automation-edit"), |project| {
                let at = target(&project.timeline, ClipId(clip.0))?;
                let slot = &mut project.timeline.tracks[at.0].clips[at.1].effects.lut;
                let strength = slot.as_ref().map_or(1.0, |old| old.strength);
                *slot = Some(LutFilter { path, strength });
                Ok(())
            })
            .map_err(failure)?;
        self.inputs.lut.consume();
        let changed = app.doc.editor.revision() != before;
        if changed {
            notify_changed(app);
            ctx.request_repaint();
        }
        Ok(Outcome::ClipLutSet {
            document: self.document_ref(app),
            clip,
            changed,
        })
    }
}
