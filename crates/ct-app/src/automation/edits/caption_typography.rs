//! Existing accepted-cue size/margin scalars, with no font lookup or curve change.
use super::super::protocol::{
    CAPTION_MILLIPIXELS_PER_PIXEL, MAX_CAPTION_MARGIN_MILLIPIXELS, MAX_CAPTION_SIZE_MILLIPIXELS,
    MIN_CAPTION_SIZE_MILLIPIXELS,
};
use ct_model::EditError;
use ct_model::captions::{Caption, CaptionId, CaptionTrack};

fn cue(lane: &mut CaptionTrack, id: CaptionId) -> ct_model::EditResult<&mut Caption> {
    let mut matches = lane.cues.iter_mut().filter(|cue| cue.id == id);
    let cue = matches.next().ok_or(EditError::NotFound)?;
    if matches.next().is_some() {
        return Err(EditError::UnsupportedGroup(
            "automation caption identity is ambiguous".into(),
        ));
    }
    Ok(cue)
}

pub(super) fn set_size(
    lane: &mut CaptionTrack,
    id: CaptionId,
    millipixels: u64,
) -> ct_model::EditResult<()> {
    if !(MIN_CAPTION_SIZE_MILLIPIXELS..=MAX_CAPTION_SIZE_MILLIPIXELS).contains(&millipixels) {
        return Err(EditError::InvalidTime);
    }
    // The integer is admitted before casting; ordinary f32 division can quantize.
    let value = millipixels as f32 / CAPTION_MILLIPIXELS_PER_PIXEL as f32;
    let size = &mut cue(lane, id)?.style.text.size;
    if *size != value {
        *size = value;
    }
    Ok(())
}

pub(super) fn set_margin(
    lane: &mut CaptionTrack,
    id: CaptionId,
    millipixels: u64,
) -> ct_model::EditResult<()> {
    if millipixels > MAX_CAPTION_MARGIN_MILLIPIXELS {
        return Err(EditError::InvalidTime);
    }
    let value = millipixels as f32 / CAPTION_MILLIPIXELS_PER_PIXEL as f32;
    let margin = &mut cue(lane, id)?.style.margin;
    // Equal -0/+0 must preserve the original saved bits and remain inert.
    if *margin != value {
        *margin = value;
    }
    Ok(())
}

#[cfg(test)]
#[path = "caption_typography/tests.rs"]
mod tests;
