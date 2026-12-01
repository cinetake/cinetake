//! Retained parsed approval -> existing human review; no file or renderer work.
use super::*;
use crate::custom_color::{self, ReviewError};
use ct_model::{ClipId, ClipSource};

impl Session {
    fn color_effect_review_admit(
        &self,
        app: &EditorApp,
        ctx: &Context,
        document: Option<&DocumentRef>,
        id: ClipId,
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
                "finish the active operation or human color review first",
            ));
        }
        if app.state.selection.as_slice() != [id] {
            return Err(Failure::new(
                Code::InvalidEdit,
                "select exactly the addressed moving picture first",
            ));
        }
        let mut found = app.project().timeline.tracks.iter().flat_map(|track| {
            track
                .clips
                .iter()
                .filter(move |clip| clip.id == id)
                .map(move |clip| (track, clip))
        });
        let (track, clip) = found
            .next()
            .ok_or_else(|| Failure::new(Code::NotFound, "clip is absent from the current focus"))?;
        if found.next().is_some() {
            return Err(Failure::new(
                Code::InvalidEdit,
                "focused clip identity is ambiguous",
            ));
        }
        if track.locked {
            return Err(Failure::new(
                Code::Locked,
                "the selected picture track is locked",
            ));
        }
        if clip.is_still()
            || !matches!(
                clip.source,
                ClipSource::Media {
                    video_stream: Some(_),
                    ..
                }
            )
        {
            return Err(Failure::new(
                Code::InvalidEdit,
                "color package review requires an ordinary moving Media picture",
            ));
        }
        if !app.doc.editor.path().is_empty() {
            super::super::focused_scope::admit(
                &app.root_project().timeline,
                app.doc.editor.path(),
                ct_model::Time::ZERO,
            )?;
        }
        Ok(())
    }

    pub(super) fn review_color_effect_from_grant(
        &mut self,
        app: &mut EditorApp,
        ctx: &Context,
        document: Option<&DocumentRef>,
        clip: U64,
        grant: U64,
    ) -> Result<Outcome, Failure> {
        self.color_effect_review_admit(app, ctx, document, ClipId(clip.0))?;
        let package = self
            .inputs
            .effect_review
            .current(app, grant.0)?
            .package
            .clone();
        let handle = custom_color::open_review(app, ClipId(clip.0), package.defaults()).map_err(
            |error| {
                let code = match error {
                    ReviewError::Busy => Code::Busy,
                    ReviewError::NotFound => Code::NotFound,
                    ReviewError::Locked => Code::Locked,
                    ReviewError::InvalidTarget | ReviewError::InvalidEffect => Code::InvalidEdit,
                };
                Failure::new(
                    code,
                    "the retained color package review could not be opened",
                )
            },
        )?;
        if let Err(error) = self.inputs.effect_review.consume(grant.0) {
            custom_color::revoke_if_owned(app, &handle);
            return Err(error);
        }
        if let Some(previous) = self.color_effect_review.take() {
            custom_color::revoke_if_owned(app, &previous);
        }
        self.color_effect_review = Some(handle);
        ctx.request_repaint();
        Ok(Outcome::ColorEffectReviewOpened {
            document: self.document_ref(app),
            clip,
        })
    }

    /// Call after revocation and before dropping this session, with the app in hand.
    pub(in crate::automation) fn revoke_color_effect_review(&mut self, app: &mut EditorApp) {
        if let Some(handle) = self.color_effect_review.take() {
            custom_color::revoke_if_owned(app, &handle);
        }
    }
}
