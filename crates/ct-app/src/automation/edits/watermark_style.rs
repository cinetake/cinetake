//! Existing saved watermark scalar style only; never inspect image resources.
use super::super::protocol::valid_watermark_style;
use ct_model::{EditError, Project};
pub(super) fn set(
    project: &mut Project,
    size: u64,
    opacity: u64,
    margin: u64,
) -> ct_model::EditResult<()> {
    if project.timeline.tracks.iter().any(|track| track.locked) {
        return Err(EditError::Locked);
    }
    if !valid_watermark_style(size, opacity, margin) {
        return Err(EditError::InvalidTime);
    }
    let watermark = project
        .settings
        .watermark
        .as_mut()
        .ok_or(EditError::NotFound)?;
    let [size, opacity, margin] = [
        size as f32 / 1000000.0,
        opacity as f32 / 1000000.0,
        margin as f32 / 1000.0,
    ];
    for (saved, value) in [
        (&mut watermark.size, size),
        (&mut watermark.opacity, opacity),
        (&mut watermark.margin, margin),
    ] {
        if *saved != value {
            *saved = value;
        }
    }
    Ok(())
}
pub(super) fn same(a: &Project, b: &Project) -> bool {
    match (&a.settings.watermark, &b.settings.watermark) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.enabled == b.enabled
                && a.path == b.path
                && a.anchor == b.anchor
                && a.size.to_bits() == b.size.to_bits()
                && a.opacity.to_bits() == b.opacity.to_bits()
                && a.margin.to_bits() == b.margin.to_bits()
        }
        _ => false,
    }
}
#[cfg(test)]
#[path = "watermark_style/tests.rs"]
mod tests;
