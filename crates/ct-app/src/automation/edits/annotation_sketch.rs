//! Bounded canonical sketch authoring; custom/trimmed/baked progress is never overwritten.
use super::super::protocol::valid_annotation_sketch_duration;
use ct_model::{
    Annotation, ClipId, ClipSource, Easing, EditError, Time, Timeline,
    annotation::{AnnotationKind, ShapeKind},
    sketch::Sketch,
};

fn target(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<&mut Annotation> {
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
    if annotation.freehand.is_some()
        || !matches!(
            annotation.kind,
            AnnotationKind::Line { .. } | AnnotationKind::Shape(ShapeKind::Ellipse)
        )
    {
        return Err(unsupported());
    }
    Ok(annotation)
}
fn unsupported() -> EditError {
    EditError::UnsupportedGroup(
        "sketch controls require an existing Line or Ellipse without freehand geometry".into(),
    )
}
fn canonical_duration(saved: &Sketch) -> Option<Time> {
    let [first, last] = saved.progress.keyframes.as_slice() else {
        return None;
    };
    (saved.progress.value.to_bits() == 0.0_f32.to_bits()
        && first.time == Time::ZERO
        && first.value.to_bits() == 0.0_f32.to_bits()
        && first.easing == Easing::Linear
        && last.time > Time::ZERO
        && last.value.to_bits() == 1.0_f32.to_bits()
        && last.easing == Easing::Linear)
        .then_some(last.time)
}
pub(super) fn set(timeline: &mut Timeline, id: ClipId, duration: i64) -> ct_model::EditResult<()> {
    if !valid_annotation_sketch_duration(duration) {
        return Err(EditError::InvalidTime);
    }
    let annotation = target(timeline, id)?;
    let duration = Time(duration);
    if let Some(saved) = annotation.sketch.as_ref() {
        let old = canonical_duration(saved).ok_or_else(|| {
            EditError::UnsupportedGroup(
                "custom, trimmed or baked sketch progress cannot be replaced".into(),
            )
        })?;
        if old == duration {
            return Ok(());
        }
    }
    annotation.sketch = Some(Sketch::new(duration));
    Ok(())
}
pub(super) fn clear(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<()> {
    let _ = target(timeline, id)?.sketch.take();
    Ok(())
}

#[cfg(test)]
#[path = "annotation_sketch/tests.rs"]
mod tests;
