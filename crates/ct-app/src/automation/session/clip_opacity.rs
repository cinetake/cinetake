//! O(1) stored-state inspection; never walks keys, samples or reads sources.
use super::ClipOpacity;
use ct_model::Clip;

pub(super) fn inspect(clip: &Clip) -> ClipOpacity {
    let opacity = &clip.transform.opacity;
    if opacity.keyframes.is_empty() {
        ClipOpacity::from_saved_constant(opacity.value)
    } else {
        // Even malformed/nonfinite authored keys remain deliberately opaque.
        // Custom asserts presence only, not a usable curve or sampled opacity.
        ClipOpacity::Custom {}
    }
}
