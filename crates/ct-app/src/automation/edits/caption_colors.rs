//! Only accepted caption foreground/background colors; no whole-style overwrite.
use super::super::protocol::CaptionBackground;
use super::*;
use ct_model::captions::{CaptionId, CaptionTrack};

pub(super) fn set(
    lane: &mut CaptionTrack,
    id: CaptionId,
    foreground: [u8; 4],
    background: CaptionBackground,
) -> ct_model::EditResult<()> {
    let cue = lane.cue_mut(id).ok_or(EditError::NotFound)?;
    let background = match background {
        CaptionBackground::None => None,
        CaptionBackground::Rgba(color) => Some(color),
    };
    if cue.style.text.color != foreground || cue.style.background != background {
        cue.style.text.color = foreground;
        cue.style.background = background;
    }
    Ok(())
}
