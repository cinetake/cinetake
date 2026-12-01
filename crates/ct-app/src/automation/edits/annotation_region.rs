//! Existing RegionEffect parameters only; the saved effect kind is never changed.
use super::super::protocol::{AnnotationRegionAmount, valid_annotation_region_amount};
use ct_model::{
    ClipId, ClipSource, EditError, Timeline,
    annotation::{AnnotationKind, EffectKind, RegionEffect},
};

fn target(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<&mut RegionEffect> {
    let mut matching = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
    });
    let (track, index) = matching.next().ok_or(EditError::NotFound)?;
    if matching.next().is_some() {
        return Err(EditError::UnsupportedGroup(
            "automation annotation identity is ambiguous".into(),
        ));
    }
    let row = &mut timeline.tracks[track];
    if row.locked {
        return Err(EditError::Locked);
    }
    let ClipSource::Annotation(annotation) = &mut row.clips[index].source else {
        return Err(unsupported());
    };
    let AnnotationKind::Effect(effect) = &mut annotation.kind else {
        return Err(unsupported());
    };
    Ok(effect)
}
fn unsupported() -> EditError {
    EditError::UnsupportedGroup("region parameters require an existing Effect annotation".into())
}
pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    amount: &AnnotationRegionAmount,
    feather_millipixels: u64,
    ellipse: bool,
) -> ct_model::EditResult<()> {
    if !valid_annotation_region_amount(amount) || feather_millipixels > 200_000 {
        return Err(EditError::InvalidTime);
    }
    let saved = target(timeline, id)?;
    let amount = match (saved.kind, amount) {
        (EffectKind::Blur, AnnotationRegionAmount::Pixels { millipixels })
            if millipixels.0 <= 100_000 =>
        {
            millipixels.0 as f32 / 1000.0
        }
        (EffectKind::Pixelate, AnnotationRegionAmount::Pixels { millipixels })
            if millipixels.0 >= 2_000 =>
        {
            millipixels.0 as f32 / 1000.0
        }
        (EffectKind::Highlight | EffectKind::Spotlight, AnnotationRegionAmount::Ratio { ppm }) => {
            ppm.0 as f32 / 1_000_000.0
        }
        _ => {
            return Err(EditError::UnsupportedGroup(
                "region amount unit/range does not match its saved effect kind".into(),
            ));
        }
    };
    let feather = feather_millipixels as f32 / 1000.0;
    if saved.amount != amount {
        saved.amount = amount;
    }
    if saved.feather != feather {
        saved.feather = feather;
    }
    if saved.ellipse != ellipse {
        saved.ellipse = ellipse;
    }
    Ok(())
}

#[cfg(test)]
#[path = "annotation_region/tests.rs"]
mod tests;
