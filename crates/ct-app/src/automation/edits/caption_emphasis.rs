//! Only existing accepted font emphasis flags, never an inferred font face.
use ct_model::captions::{CaptionId, CaptionTrack};

pub(super) fn set(
    lane: &mut CaptionTrack,
    id: CaptionId,
    bold: bool,
    italic: bool,
) -> ct_model::EditResult<()> {
    let mut matches = lane.cues.iter_mut().filter(|cue| cue.id == id);
    let cue = matches.next().ok_or(ct_model::EditError::NotFound)?;
    if matches.next().is_some() {
        return Err(ct_model::EditError::UnsupportedGroup(
            "automation caption identity is ambiguous".into(),
        ));
    }
    if cue.style.text.bold != bold || cue.style.text.italic != italic {
        cue.style.text.bold = bold;
        cue.style.text.italic = italic;
    }
    Ok(())
}

#[cfg(test)]
#[path = "caption_emphasis/tests.rs"]
mod tests;
