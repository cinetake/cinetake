//! A literal family request only; no path interpretation, font lookup or loading.
use super::super::protocol::valid_caption_font;
use ct_model::EditError;
use ct_model::captions::{CaptionId, CaptionTrack};

pub(super) fn set(lane: &mut CaptionTrack, id: CaptionId, font: &str) -> ct_model::EditResult<()> {
    if !valid_caption_font(font) {
        return Err(EditError::InvalidTime);
    }
    let mut matches = lane.cues.iter_mut().filter(|cue| cue.id == id);
    let cue = matches.next().ok_or(EditError::NotFound)?;
    if matches.next().is_some() {
        return Err(EditError::UnsupportedGroup(
            "automation caption identity is ambiguous".into(),
        ));
    }
    if cue.style.text.font != font {
        cue.style.text.font = font.to_owned();
    }
    Ok(())
}

#[cfg(test)]
#[path = "caption_font/tests.rs"]
mod tests;
