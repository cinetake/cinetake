//! Approved still-image import metadata, no source/file/decoder work in the command.
use super::*;
use crate::automation::inputs::{Stamp, same_source};
use ct_model::{ClipId, EditError, MediaId, MediaItem, Project, cursor_edit::CursorReplacement};
fn eligible(item: &MediaItem) -> bool {
    item.id.0 > 0
        && !item.path.as_os_str().is_empty()
        && item
            .path
            .extension()
            .and_then(|suffix| suffix.to_str())
            .is_some_and(|suffix| {
                ["png", "webp", "bmp", "jpg", "jpeg", "tif", "tiff"]
                    .iter()
                    .any(|allowed| suffix.eq_ignore_ascii_case(allowed))
            })
        && item.cursor.is_none()
        && item.info.is_still_image
        && item.info.audio.is_empty()
        && item.info.video.len() == 1
        && (1..=32 * 1024 * 1024).contains(&item.info.file_size)
        && item.info.video.iter().all(|video| {
            video.width > 0
                && video.height > 0
                && u64::from(video.width) * u64::from(video.height) <= 16 * 1024 * 1024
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
fn same(saved: Option<&CursorReplacement>, item: &MediaItem) -> bool {
    matches!(saved,Some(CursorReplacement::Custom {path,hotspot}) if path==&item.path&&hotspot.iter().all(|value|*value==0.0))
}
fn apply_source(project: &mut Project, item: &MediaItem, id: ClipId) -> ct_model::EditResult<()> {
    source(project, item)?;
    edits::cursor_replacement_admit(project, id)?;
    let at = project.timeline.find(id).ok_or(EditError::NotFound)?;
    let cursor = &mut project.timeline.tracks[at.track].clips[at.index].cursor;
    let mut hotspot = [0.0, 0.0];
    if let Some(CursorReplacement::Custom { hotspot: old, .. }) = &cursor.replacement {
        for (value, old) in hotspot.iter_mut().zip(old) {
            if *old == 0.0 {
                *value = *old;
            }
        }
    }
    cursor.replacement = Some(CursorReplacement::Custom {
        path: item.path.clone(),
        hotspot,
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
        "cursor image selection refused; nothing was applied",
    )
}
impl Session {
    fn cursor_image_admit(
        &self,
        app: &EditorApp,
        ctx: &Context,
        document: Option<&DocumentRef>,
        clip: ClipId,
    ) -> Result<(), Failure> {
        self.fresh(app, document)?;
        automation_mutation_ready(app)?;
        if self.files.busy()
            || self.inputs.busy()
            || ctx.egui_wants_keyboard_input()
            || app.state.project_format.is_open()
            || app.custom_color.is_open()
        {
            return Err(Failure::new(
                Code::Busy,
                "finish the active operation or human draft first",
            ));
        }
        if !app.doc.editor.path().is_empty() {
            super::super::focused_scope::admit(
                &app.root_project().timeline,
                app.doc.editor.path(),
                ct_model::Time::ZERO,
            )?;
        }
        edits::cursor_replacement_admit(app.project(), clip).map_err(failure)
    }
    pub(super) fn cursor_image_from_media(
        &self,
        app: &mut EditorApp,
        ctx: &Context,
        document: Option<&DocumentRef>,
        clip: U64,
        media: U64,
    ) -> Result<Outcome, Failure> {
        let id = ClipId(clip.0);
        self.cursor_image_admit(app, ctx, document, id)?;
        let item = self
            .inputs
            .current_import(app, MediaId(media.0))
            .ok_or_else(|| {
                Failure::new(
                    Code::NotFound,
                    "cursor image has no current successful approved import in this session",
                )
            })?
            .clone();
        if !eligible(&item) {
            return Err(Failure::new(
                Code::InvalidEdit,
                "cursor image requires one bounded imported raster still without audio/cursor",
            ));
        }
        source(app.root_project(), &item).map_err(|_| {
            Failure::new(Code::StaleDocument, "approved cursor image source changed")
        })?;
        let stamp = Stamp::capture(app);
        self.cursor_image_admit(app, ctx, document, id)?;
        if !stamp.matches(app)
            || !self
                .inputs
                .current_import(app, item.id)
                .is_some_and(|current| same_source(current, &item))
        {
            return Err(Failure::new(
                Code::StaleDocument,
                "approved cursor image authority changed",
            ));
        }
        let saved = app
            .project()
            .timeline
            .clip(id)
            .ok_or_else(|| failure(EditError::NotFound))?;
        if same(saved.cursor.replacement.as_ref(), &item) {
            return Ok(Outcome::ClipCursorImageSet {
                document: self.document_ref(app),
                clip,
                changed: false,
            });
        }
        let before = app.doc.editor.revision();
        app.doc
            .editor
            .apply_edit(&ct_i18n::tr("automation-edit"), |project| {
                apply_source(project, &item, id)
            })
            .map_err(failure)?;
        let changed = app.doc.editor.revision() != before;
        if changed {
            notify_changed(app);
            ctx.request_repaint();
        }
        Ok(Outcome::ClipCursorImageSet {
            document: self.document_ref(app),
            clip,
            changed,
        })
    }
}
#[cfg(test)]
#[path = "cursor_image_media/tests.rs"]
mod tests;
