//! Static unit-square corners through the existing picture/layout ownership rules.
use super::super::protocol::{ClipCornerPoint, Edit, EditResult, valid_clip_corner_pin};
use ct_model::{Animatable, Clip, ClipId, EditError, Timeline, motion::CornerPin};

fn target(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<&mut Clip> {
    if id.0 == 0 {
        return Err(EditError::InvalidTime);
    }
    let mut matching = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
    });
    let (track, index) = matching.next().ok_or(EditError::NotFound)?;
    if matching.next().is_some() {
        return Err(EditError::UnsupportedGroup(
            "automation clip identity is ambiguous".into(),
        ));
    }
    let track = &mut timeline.tracks[track];
    if track.locked {
        return Err(EditError::Locked);
    }
    let clip = &mut track.clips[index];
    if !clip.source.has_video() || clip.timed_layout.is_some() {
        return Err(EditError::UnsupportedGroup(
            "corner pin editing requires a picture clip with its timed layout explicitly detached"
                .into(),
        ));
    }
    Ok(clip)
}

pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    corners: [ClipCornerPoint; 4],
) -> ct_model::EditResult<()> {
    if !valid_clip_corner_pin(&corners) {
        return Err(EditError::InvalidTime);
    }
    let clip = target(timeline, id)?;
    if clip
        .transform
        .corner_pin
        .as_ref()
        .is_some_and(|pin| pin.points.iter().any(|point| !point.keyframes.is_empty()))
    {
        return Err(EditError::UnsupportedGroup(
            "authored corner pin keys cannot be replaced; Clear is explicit removal".into(),
        ));
    }
    let values = corners.map(|point| {
        [
            point.x_ppm.0 as f32 / 1_000_000.0,
            point.y_ppm.0 as f32 / 1_000_000.0,
        ]
    });
    // An admitted equal constant keeps its saved zero signs. Quad validity is
    // deliberately not inferred: the ordinary UI/renderer keep their policy.
    if clip.transform.corner_pin.as_ref().is_none_or(|pin| {
        !pin.points
            .iter()
            .zip(values)
            .all(|(point, value)| point.value == value)
    }) {
        clip.transform.corner_pin = Some(CornerPin {
            points: values.map(Animatable::constant),
        });
    }
    Ok(())
}

pub(super) fn clear(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<()> {
    let _ = target(timeline, id)?.transform.corner_pin.take();
    Ok(())
}

pub(super) fn apply(timeline: &mut Timeline, edit: &Edit) -> ct_model::EditResult<EditResult> {
    match edit {
        Edit::SetClipCornerPin { clip, corners } => {
            set(timeline, ClipId(clip.0), *corners)?;
            Ok(EditResult::SetClipCornerPin { clip: *clip })
        }
        Edit::ClearClipCornerPin { clip } => {
            clear(timeline, ClipId(clip.0))?;
            Ok(EditResult::ClearClipCornerPin { clip: *clip })
        }
        _ => unreachable!(),
    }
}

fn same_slot(before: Option<&CornerPin>, after: Option<&CornerPin>) -> bool {
    match (before, after) {
        (None, None) => true,
        (Some(a), Some(b)) => a.points.iter().zip(&b.points).all(|(a, b)| {
            a.value.map(f32::to_bits) == b.value.map(f32::to_bits)
                && a.keyframes.len() == b.keyframes.len()
                && a.keyframes.iter().zip(&b.keyframes).all(|(a, b)| {
                    a.time == b.time
                        && a.easing == b.easing
                        && a.value.map(f32::to_bits) == b.value.map(f32::to_bits)
                })
        }),
        _ => false,
    }
}

pub(super) fn same(before: &Timeline, after: &Timeline) -> bool {
    before.tracks.len() == after.tracks.len()
        && before.tracks.iter().zip(&after.tracks).all(|(a, b)| {
            a.id == b.id
                && a.clips.len() == b.clips.len()
                && a.clips.iter().zip(&b.clips).all(|(a, b)| {
                    a.id == b.id
                        && same_slot(
                            a.transform.corner_pin.as_ref(),
                            b.transform.corner_pin.as_ref(),
                        )
                })
        })
}

#[cfg(test)]
#[path = "clip_corner_pin/tests.rs"]
mod tests;
