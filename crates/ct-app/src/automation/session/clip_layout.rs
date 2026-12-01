//! Constant-time borrowed fields only: no recipe validation, matching or scans.
use super::{ClipLayoutInfo, I64, LayoutRole, U64};
use ct_model::{Clip, timed_layout::Role};

pub(super) fn inspect(clip: &Clip) -> ClipLayoutInfo {
    match clip.timed_layout.as_ref() {
        None => ClipLayoutInfo::None {},
        Some(recipe) => ClipLayoutInfo::Recipe {
            role: match recipe.role {
                Role::Screen => LayoutRole::Screen,
                Role::Camera => LayoutRole::Camera,
            },
            local_start: I64(recipe.local_start.ticks()),
            duration: I64(recipe.sequence.duration.ticks()),
            segment_count: U64(recipe.sequence.segments.len() as u64),
        },
    }
}

#[cfg(test)]
#[path = "clip_layout/tests.rs"]
mod tests;
