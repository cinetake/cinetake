//! Imported media coverage uses the unchanged renderer and receiver source clock.
use super::*;
use crate::automation::inputs::{Stamp, same_source};
use ct_model::{
    ClipId, EditError, MediaId, MediaItem, Project, Time,
    matte::{Matte, MatteSource},
};
fn eligible(item: &MediaItem) -> bool {
    item.id.0 > 0
        && !item.path.as_os_str().is_empty()
        && item.cursor.is_none()
        && item.info.video.len() == 1
        && (item.info.is_still_image || item.info.duration > Time::ZERO)
        && item.info.video.iter().all(|video| {
            video.width > 0
                && video.height > 0
                && video
                    .frame_rate
                    .is_none_or(|rate| rate.num > 0 && rate.den > 0)
        })
}
fn source(project: &Project, item: &MediaItem) -> ct_model::EditResult<()> {
    let mut found = project.media.iter().filter(|saved| saved.id == item.id);
    let saved = found.next().ok_or(EditError::NotFound)?;
    if found.next().is_some() || !same_source(saved, item) || !eligible(saved) {
        return Err(EditError::InvalidTime);
    }
    Ok(())
}
fn target(project: &Project, id: ClipId) -> ct_model::EditResult<(usize, usize)> {
    if id.0 == 0 {
        return Err(EditError::NotFound);
    }
    let mut found = project
        .timeline
        .tracks
        .iter()
        .enumerate()
        .flat_map(|(track, row)| {
            row.clips
                .iter()
                .enumerate()
                .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
        });
    let at = found.next().ok_or(EditError::NotFound)?;
    if found.next().is_some() {
        return Err(EditError::InvalidTime);
    }
    let row = &project.timeline.tracks[at.0];
    if row.locked {
        return Err(EditError::Locked);
    }
    let clip = &row.clips[at.1];
    if clip.duration <= Time::ZERO || !clip.source.has_video() {
        return Err(EditError::InvalidTime);
    }
    Ok(at)
}
fn apply_source(
    project: &mut Project,
    item: &MediaItem,
    id: ClipId,
    mode: ClipMatteMode,
) -> ct_model::EditResult<()> {
    source(project, item)?;
    let at = target(project, id)?;
    // Recipe, audio, source clock, geometry and all other FX remain untouched.
    project.timeline.tracks[at.0].clips[at.1].effects.matte = Some(Matte {
        source: MatteSource::Media(item.id),
        mode: mode.into(),
    });
    Ok(())
}
fn failure(error: EditError) -> Failure {
    Failure::new(
        match error {
            EditError::Locked => Code::Locked,
            EditError::NotFound => Code::NotFound,
            _ => Code::InvalidEdit,
        },
        "media matte refused; nothing was applied",
    )
}
impl Session {
    fn media_matte_admit(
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
                "finish the active operation or project-format draft first",
            ));
        }
        if !app.doc.editor.path().is_empty() {
            return Err(Failure::new(
                Code::InvalidEdit,
                "media matte selection currently requires root focus",
            ));
        }
        target(app.root_project(), clip).map_err(failure)
    }
    pub(super) fn matte_from_media(
        &self,
        app: &mut EditorApp,
        ctx: &Context,
        document: Option<&DocumentRef>,
        clip: U64,
        media: U64,
        mode: ClipMatteMode,
    ) -> Result<Outcome, Failure> {
        self.media_matte_admit(app, ctx, document, ClipId(clip.0))?;
        let item = self
            .inputs
            .current_import(app, MediaId(media.0))
            .ok_or_else(|| {
                Failure::new(
                    Code::NotFound,
                    "matte media has no current successful approved import in this session",
                )
            })?
            .clone();
        if !eligible(&item) {
            return Err(Failure::new(
                Code::InvalidEdit,
                "media matte requires one valid imported image/video descriptor without cursor",
            ));
        }
        source(app.root_project(), &item).map_err(failure)?;
        let stamp = Stamp::capture(app);
        // Synchronous: no decoder, wait, event pump, navigation or live-edit finish.
        let at = self.media_matte_admit(app, ctx, document, ClipId(clip.0))?;
        if !stamp.matches(app)
            || !self
                .inputs
                .current_import(app, item.id)
                .is_some_and(|current| same_source(current, &item))
        {
            return Err(Failure::new(
                Code::StaleDocument,
                "approved media matte authority changed",
            ));
        }
        let matte = Some(Matte {
            source: MatteSource::Media(item.id),
            mode: mode.into(),
        });
        if app.root_project().timeline.tracks[at.0].clips[at.1]
            .effects
            .matte
            == matte
        {
            return Ok(Outcome::ClipMatteSet {
                document: self.document_ref(app),
                clip,
                changed: false,
            });
        }
        let before = app.doc.editor.revision();
        app.doc
            .editor
            .apply_edit(&ct_i18n::tr("automation-edit"), |project| {
                apply_source(project, &item, ClipId(clip.0), mode)
            })
            .map_err(failure)?;
        let changed = app.doc.editor.revision() != before;
        if changed {
            notify_changed(app);
            ctx.request_repaint();
        }
        Ok(Outcome::ClipMatteSet {
            document: self.document_ref(app),
            clip,
            changed,
        })
    }
}
#[cfg(test)]
#[path = "media_matte/tests.rs"]
mod tests;
