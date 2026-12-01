//! Only the existing accepted caption horizontal-alignment field is written.
use super::super::protocol::CaptionAlignment;
use ct_model::captions::{CaptionId, CaptionTrack};

pub(super) fn set(
    lane: &mut CaptionTrack,
    id: CaptionId,
    alignment: CaptionAlignment,
) -> ct_model::EditResult<()> {
    let cue = lane.cue_mut(id).ok_or(ct_model::EditError::NotFound)?;
    let alignment = alignment.into();
    if cue.style.text.align != alignment {
        cue.style.text.align = alignment;
    }
    Ok(())
}
