//! Source-independent stored replacement observation, without file access.
use super::super::protocol::ClipCursorReplacement;
pub(super) fn inspect(clip: &ct_model::Clip) -> ClipCursorReplacement {
    ClipCursorReplacement::from_saved(clip.cursor.replacement.as_ref())
}
