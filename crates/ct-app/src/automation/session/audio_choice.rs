//! UI-thread admission delegates to the existing selected-clip choice authority.
use super::*;

impl Session {
    pub(super) fn choose_audio_stream(
        &self,
        app: &mut EditorApp,
        ctx: &Context,
        clip: U64,
        audio_stream: U64,
    ) -> Result<Outcome, Failure> {
        let target = usize::try_from(audio_stream.0).map_err(|_| {
            Failure::new(Code::InvalidEdit, "audio stream index is not representable")
        })?;
        let changed =
            crate::ui::audio_stream::choose_selected(app, ct_model::ClipId(clip.0), target)
                .ok_or_else(|| {
                    Failure::new(
                        Code::InvalidEdit,
                        "the selected clip audio choice is unavailable",
                    )
                })?;
        if changed {
            ctx.request_repaint();
        }
        Ok(Outcome::AudioStreamChosen {
            document: self.document_ref(app),
            clip,
            audio_stream,
            changed,
        })
    }
}
