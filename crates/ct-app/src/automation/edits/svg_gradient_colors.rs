//! Existing SVG gradient table stop overrides only; shared paint uses stay coupled.
use super::super::protocol::{Code, Edit, EditResult, Failure};
use ct_model::{ClipId, ClipSource, EditError, Timeline, svg::SvgArtwork};
use std::sync::Arc;

type Color = Option<[u8; 4]>;
struct Address<'a> {
    track: usize,
    clip_at: usize,
    source: &'a Arc<SvgArtwork>,
    gradient: usize,
    stop: usize,
    original: [u8; 4],
    previous: Color,
}

fn resolve(
    timeline: &Timeline,
    clip: ClipId,
    shape: u64,
    stroke: bool,
    stop: u64,
) -> ct_model::EditResult<Address<'_>> {
    if clip.0 == 0 {
        return Err(EditError::NotFound);
    }
    let mut matches = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, saved)| (saved.id == clip).then_some((track, index)))
    });
    let (track, clip_at) = matches.next().ok_or(EditError::NotFound)?;
    if matches.next().is_some() {
        return Err(EditError::UnsupportedGroup(
            "SVG gradient clip identity is ambiguous".into(),
        ));
    }
    let row = &timeline.tracks[track];
    if row.locked {
        return Err(EditError::Locked);
    }
    let ClipSource::Svg(source) = &row.clips[clip_at].source else {
        return Err(EditError::NotFound);
    };
    let shape = usize::try_from(shape)
        .ok()
        .and_then(|index| source.shapes.get(index))
        .ok_or(EditError::NotFound)?;
    let paint = if stroke {
        shape.stroke.map(|value| value.paint)
    } else {
        shape.fill.map(|value| value.paint)
    };
    let gradient = paint
        .and_then(|value| value.gradient)
        .ok_or(EditError::NotFound)?;
    let stop = usize::try_from(stop).map_err(|_| EditError::NotFound)?;
    let saved = source
        .gradients
        .get(gradient)
        .and_then(|gradient| gradient.stops().get(stop))
        .ok_or(EditError::NotFound)?;
    Ok(Address {
        track,
        clip_at,
        source,
        gradient,
        stop,
        original: saved.original,
        previous: saved.override_color,
    })
}

fn fields(edit: &Edit) -> (ClipId, u64, bool, u64, Color) {
    match edit {
        Edit::SetSvgGradientStopColor {
            clip,
            shape_index,
            stroke,
            stop_index,
            color,
        } => (
            ClipId(clip.0),
            shape_index.0,
            *stroke,
            stop_index.0,
            Some(*color),
        ),
        Edit::ResetSvgGradientStopColor {
            clip,
            shape_index,
            stroke,
            stop_index,
        } => (ClipId(clip.0), shape_index.0, *stroke, stop_index.0, None),
        _ => unreachable!("SVG gradient color edit"),
    }
}
fn result(edit: &Edit) -> EditResult {
    match edit {
        Edit::SetSvgGradientStopColor {
            clip,
            shape_index,
            stroke,
            stop_index,
            ..
        } => EditResult::SetSvgGradientStopColor {
            clip: *clip,
            shape_index: *shape_index,
            stroke: *stroke,
            stop_index: *stop_index,
        },
        Edit::ResetSvgGradientStopColor {
            clip,
            shape_index,
            stroke,
            stop_index,
        } => EditResult::ResetSvgGradientStopColor {
            clip: *clip,
            shape_index: *shape_index,
            stroke: *stroke,
            stop_index: *stop_index,
        },
        _ => unreachable!("SVG gradient color edit"),
    }
}
pub(super) fn is_edit(edit: &Edit) -> bool {
    matches!(
        edit,
        Edit::SetSvgGradientStopColor { .. } | Edit::ResetSvgGradientStopColor { .. }
    )
}
fn normalized(color: Color, original: [u8; 4]) -> ct_model::EditResult<Color> {
    if color.is_some_and(|value| value[3] != 255) {
        return Err(EditError::InvalidTime);
    }
    Ok(color.filter(|value| *value != original))
}

pub(super) fn apply(timeline: &mut Timeline, edit: &Edit) -> ct_model::EditResult<EditResult> {
    let (clip, shape, stroke, stop, color) = fields(edit);
    let address = resolve(timeline, clip, shape, stroke, stop)?;
    let color = normalized(color, address.original)?;
    if address.previous != color {
        let (track, clip_at, gradient, stop) = (
            address.track,
            address.clip_at,
            address.gradient,
            address.stop,
        );
        let ClipSource::Svg(source) = &mut timeline.tracks[track].clips[clip_at].source else {
            unreachable!("resolved SVG source")
        };
        Arc::make_mut(source).gradients[gradient].stops_mut()[stop].override_color = color;
    }
    Ok(result(edit))
}

// Simulate only override slots in an ordered pure-family batch. Every source,
// address and local lock is resolved even if its requested value is already equal.
// Parent owner/ref/Busy/ancestor/fixed-point guards run before this helper.
pub(super) fn unchanged(
    timeline: &Timeline,
    edits: &[Edit],
) -> Result<Option<Vec<EditResult>>, Failure> {
    if edits.is_empty() || !edits.iter().all(is_edit) {
        return Ok(None);
    }
    struct Slot<'a> {
        clip: ClipId,
        source: &'a Arc<SvgArtwork>,
        gradient: usize,
        stop: usize,
        before: Color,
        after: Color,
    }
    let mut slots: Vec<Slot<'_>> = Vec::with_capacity(edits.len());
    let mut operations = Vec::with_capacity(edits.len());
    for (index, edit) in edits.iter().enumerate() {
        let (clip, shape, stroke, stop, color) = fields(edit);
        let operation = (|| -> ct_model::EditResult<()> {
            let address = resolve(timeline, clip, shape, stroke, stop)?;
            let color = normalized(color, address.original)?;
            if let Some(slot) = slots.iter_mut().find(|slot| {
                slot.clip == clip && slot.gradient == address.gradient && slot.stop == address.stop
            }) {
                if !Arc::ptr_eq(slot.source, address.source) {
                    return Err(EditError::UnsupportedGroup(
                        "SVG source identity changed".into(),
                    ));
                }
                slot.after = color;
            } else {
                slots.push(Slot {
                    clip,
                    source: address.source,
                    gradient: address.gradient,
                    stop: address.stop,
                    before: address.previous,
                    after: color,
                });
            }
            Ok(())
        })();
        operation.map_err(|error| {
            let code = match error {
                EditError::Locked => Code::Locked,
                EditError::NotFound => Code::NotFound,
                _ => Code::InvalidEdit,
            };
            let mut failure = Failure::new(
                code,
                "SVG gradient color batch refused; nothing was applied",
            );
            failure.operation = Some(index as u32);
            failure
        })?;
        operations.push(result(edit));
    }
    Ok(slots
        .iter()
        .all(|slot| slot.before == slot.after)
        .then_some(operations))
}

#[cfg(test)]
#[path = "svg_gradient_colors/tests.rs"]
mod tests;
