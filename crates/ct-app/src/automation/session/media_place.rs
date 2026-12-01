//! The actual UI-thread placement route; approval and model admission stay separate.
use super::*;
use crate::automation::media_placement::{PreparedFocusedPlacement, PreparedPlacement};
use ct_model::{EditError, MediaId, Time, TrackId};

/// Scope is explicit so both old commands retain their exact root-only profile.
#[derive(Clone, Copy)]
pub(super) enum Scope {
    Root,
    Focused,
}

/// Internal distinction only: the default wire command still requires no choice.
pub(super) struct Placement {
    pub media: U64,
    pub track: U64,
    pub at: I64,
    pub audio_stream: Option<U64>,
    pub scope: Scope,
}

enum Prepared {
    Root(PreparedPlacement),
    Focused(PreparedFocusedPlacement),
}
impl Prepared {
    fn current(&self, app: &EditorApp) -> bool {
        match self {
            Self::Root(value) => value.current(app),
            Self::Focused(value) => value.current(app),
        }
    }
    fn insert(&self, project: &mut ct_model::Project) -> ct_model::EditResult<ct_model::ClipId> {
        match self {
            Self::Root(value) => value.insert(project),
            Self::Focused(value) => value.insert(project),
        }
    }
}

impl Session {
    pub(super) fn place_media(
        &self,
        app: &mut EditorApp,
        ctx: &Context,
        document: Option<&DocumentRef>,
        placement: Placement,
    ) -> Result<Outcome, Failure> {
        let Placement {
            media,
            track,
            at,
            audio_stream,
            scope,
        } = placement;
        self.fresh(app, document)?;
        automation_mutation_ready(app)?;
        if self.files.busy() || self.inputs.busy() || ctx.egui_wants_keyboard_input() {
            return Err(Failure::new(
                Code::Busy,
                "finish the active operation first",
            ));
        }
        match scope {
            Scope::Root if !app.doc.editor.path().is_empty() => {
                return Err(Failure::new(
                    Code::InvalidEdit,
                    "media placement requires the root timeline",
                ));
            }
            Scope::Focused if app.doc.editor.path().is_empty() => {
                return Err(Failure::new(
                    Code::InvalidEdit,
                    "focused placement requires an existing Group scope",
                ));
            }
            _ => {}
        }
        let item = self
            .inputs
            .current_import(app, MediaId(media.0))
            .ok_or_else(|| {
                Failure::new(
                    Code::NotFound,
                    "media has no current approved import in this session",
                )
            })?;
        let prepared = match scope {
            Scope::Root => Prepared::Root(match audio_stream {
                None => PreparedPlacement::prepare(app, item, TrackId(track.0), Time(at.0))?,
                Some(index) => {
                    let index = usize::try_from(index.0).map_err(|_| {
                        Failure::new(Code::InvalidEdit, "audio stream index is not representable")
                    })?;
                    PreparedPlacement::prepare_with_audio(
                        app,
                        item,
                        TrackId(track.0),
                        Time(at.0),
                        index,
                    )?
                }
            }),
            Scope::Focused => {
                let audio = audio_stream
                    .map(|index| {
                        usize::try_from(index.0).map_err(|_| {
                            Failure::new(
                                Code::InvalidEdit,
                                "audio stream index is not representable",
                            )
                        })
                    })
                    .transpose()?;
                Prepared::Focused(PreparedFocusedPlacement::prepare(
                    app,
                    item,
                    TrackId(track.0),
                    Time(at.0),
                    audio,
                )?)
            }
        };
        // Synchronous UI-thread ownership: no wait, event pump or live-edit finish
        // occurs between these checks and the one normal scoped transaction.
        self.fresh(app, document)?;
        automation_mutation_ready(app)?;
        if self.inputs.current_import(app, MediaId(media.0)).is_none() || !prepared.current(app) {
            return Err(Failure::new(
                Code::StaleDocument,
                "the approved media or placement authority changed",
            ));
        }
        let before = app.doc.editor.revision();
        let (clip, start, duration) = app
            .doc
            .editor
            .apply_edit(&ct_i18n::tr("automation-edit"), |project| {
                let clip = prepared.insert(project)?;
                let inserted = project.timeline.clip(clip).ok_or(EditError::NotFound)?;
                Ok((clip, inserted.start, inserted.duration))
            })
            .map_err(|error| {
                Failure::new(
                    match error {
                        EditError::Locked => Code::Locked,
                        EditError::NotFound => Code::NotFound,
                        _ => Code::InvalidEdit,
                    },
                    "media placement was refused; nothing was applied",
                )
            })?;
        if app.doc.editor.revision() != before {
            notify_changed(app);
            ctx.request_repaint();
        }
        Ok(Outcome::MediaPlaced {
            document: self.document_ref(app),
            media,
            track,
            clip: U64(clip.0),
            start: I64(start.ticks()),
            duration: I64(duration.ticks()),
        })
    }
}

#[cfg(test)]
#[path = "media_place/tests.rs"]
mod tests;
