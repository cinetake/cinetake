//! Saved literal metadata only; no font lookup, defaulting or source access.
use super::*;

pub(super) fn observe(cue: &ct_model::captions::Caption) -> CaptionFontInfo {
    let (name, name_truncated) = bounded_text(&cue.style.text.font);
    CaptionFontInfo {
        name,
        name_truncated,
    }
}
