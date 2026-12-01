//! Only successful current-session imports can supply a saved watermark image.
use super::*;
use crate::automation::inputs::{Stamp, same_source};
use ct_model::{EditError, MediaId, MediaItem, Project, project::Watermark};

fn eligible(item: &MediaItem) -> bool {
    item.id.0 > 0
        && !item.path.as_os_str().is_empty()
        && item.cursor.is_none()
        && item.info.is_still_image
        && item.info.audio.is_empty()
        && item.info.video.len() == 1
        && item.info.video.iter().all(|video| {
            video.width > 0
                && video.height > 0
                && video
                    .frame_rate
                    .is_none_or(|rate| rate.num > 0 && rate.den > 0)
        })
}
fn current_source<'a>(
    project: &'a Project,
    item: &MediaItem,
) -> ct_model::EditResult<&'a MediaItem> {
    let mut found = project.media.iter().filter(|saved| saved.id == item.id);
    let saved = found.next().ok_or(EditError::NotFound)?;
    if found.next().is_some() || !same_source(saved, item) || !eligible(saved) {
        return Err(EditError::InvalidTime);
    }
    Ok(saved)
}
fn apply_source(project: &mut Project, item: &MediaItem) -> ct_model::EditResult<()> {
    if project.timeline.tracks.iter().any(|track| track.locked) {
        return Err(EditError::Locked);
    }
    let path = current_source(project, item)?.path.clone();
    if let Some(watermark) = &mut project.settings.watermark {
        watermark.path = path;
    } else {
        project.settings.watermark = Some(Watermark {
            path,
            ..Watermark::default()
        });
    }
    Ok(())
}
impl Session {
    fn watermark_admit(
        &self,
        app: &EditorApp,
        ctx: &Context,
        document: Option<&DocumentRef>,
    ) -> Result<(), Failure> {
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
                "watermark image selection requires root focus",
            ));
        }
        if app
            .root_project()
            .timeline
            .tracks
            .iter()
            .any(|track| track.locked)
        {
            return Err(Failure::new(
                Code::Locked,
                "watermark image selection requires every root track unlocked",
            ));
        }
        Ok(())
    }
    pub(super) fn watermark_from_media(
        &self,
        app: &mut EditorApp,
        ctx: &Context,
        document: Option<&DocumentRef>,
        media: U64,
    ) -> Result<Outcome, Failure> {
        self.watermark_admit(app, ctx, document)?;
        let item = self
            .inputs
            .current_import(app, MediaId(media.0))
            .ok_or_else(|| {
                Failure::new(
                    Code::NotFound,
                    "media has no current successful approved import in this session",
                )
            })?
            .clone();
        if !eligible(&item) {
            return Err(Failure::new(
                Code::InvalidEdit,
                "watermark requires one imported still-image video descriptor without audio or cursor",
            ));
        }
        current_source(app.root_project(), &item)
            .map_err(|_| Failure::new(Code::StaleDocument, "approved watermark source changed"))?;
        let stamp = Stamp::capture(app);
        // No waits, event pump, live-edit finish, path probe or decode occurs.
        self.watermark_admit(app, ctx, document)?;
        if !stamp.matches(app)
            || !self
                .inputs
                .current_import(app, item.id)
                .is_some_and(|current| same_source(current, &item))
        {
            return Err(Failure::new(
                Code::StaleDocument,
                "approved watermark source authority changed",
            ));
        }
        if app
            .root_project()
            .settings
            .watermark
            .as_ref()
            .is_some_and(|watermark| watermark.path == item.path)
        {
            return Ok(Outcome::WatermarkSet {
                document: self.document_ref(app),
                changed: false,
            });
        }
        let before = app.doc.editor.revision();
        app.doc
            .editor
            .apply_edit(&ct_i18n::tr("automation-edit"), |project| {
                apply_source(project, &item)
            })
            .map_err(|error| {
                Failure::new(
                    match error {
                        EditError::Locked => Code::Locked,
                        EditError::NotFound => Code::NotFound,
                        _ => Code::InvalidEdit,
                    },
                    "watermark image selection refused; nothing was applied",
                )
            })?;
        let changed = app.doc.editor.revision() != before;
        if changed {
            notify_changed(app);
            ctx.request_repaint();
        }
        Ok(Outcome::WatermarkSet {
            document: self.document_ref(app),
            changed,
        })
    }
}
#[cfg(test)]
#[path = "watermark_media/tests.rs"]
mod tests;
