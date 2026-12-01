//! Existing embedded solid paint overrides, without parsing or replacing sources.
use super::super::protocol::{Edit, EditResult};
use ct_model::{
    ClipId, ClipSource, EditError, Timeline,
    svg::{SvgPaint, SvgShape},
};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub(super) struct Address {
    pub layer: u64,
    pub shape: u64,
    pub stroke: bool,
}

fn unsupported(message: &str) -> EditError {
    EditError::UnsupportedGroup(message.into())
}
fn target(timeline: &Timeline, id: ClipId) -> ct_model::EditResult<(usize, usize)> {
    if id.0 == 0 {
        return Err(EditError::NotFound);
    }
    let mut matching = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
    });
    let at = matching.next().ok_or(EditError::NotFound)?;
    if matching.next().is_some() {
        return Err(unsupported("artwork clip identity is ambiguous"));
    }
    if timeline.tracks[at.0].locked {
        return Err(EditError::Locked);
    }
    Ok(at)
}
fn shape(source: &ClipSource, address: Address) -> ct_model::EditResult<&SvgShape> {
    let index = usize::try_from(address.shape).map_err(|_| EditError::NotFound)?;
    match source {
        ClipSource::Svg(artwork) => {
            if address.layer != 0 {
                return Err(unsupported("SVG paint requires layer_index zero"));
            }
            artwork.shapes.get(index).ok_or(EditError::NotFound)
        }
        ClipSource::Lottie(artwork) => artwork
            .layers
            .get(usize::try_from(address.layer).map_err(|_| EditError::NotFound)?)
            .and_then(|layer| layer.shapes.get(index))
            .ok_or(EditError::NotFound),
        _ => Err(unsupported(
            "paint editing requires existing embedded SVG or Lottie artwork",
        )),
    }
}
fn paint(shape: &SvgShape, stroke: bool) -> Option<SvgPaint> {
    if stroke {
        shape.stroke.map(|stroke| stroke.paint)
    } else {
        shape.fill.map(|fill| fill.paint)
    }
}
pub(super) fn write(
    timeline: &mut Timeline,
    id: ClipId,
    address: Address,
    color: Option<[u8; 4]>,
) -> ct_model::EditResult<()> {
    let (track, index) = target(timeline, id)?;
    let clip = &mut timeline.tracks[track].clips[index];
    let before = paint(shape(&clip.source, address)?, address.stroke).ok_or(EditError::NotFound)?;
    if before.gradient.is_some() {
        return Err(unsupported(
            "gradient-owned paint uses separate gradient-stop editing",
        ));
    }
    // Match PaintTarget's normalization against the saved original, never the
    // currently sampled animated Lottie color. Reset changes no authored keys.
    let color = color.filter(|color| *color != before.original);
    if before.override_color == color {
        return Ok(());
    }
    let shape = match &mut clip.source {
        ClipSource::Svg(artwork) => &mut Arc::make_mut(artwork).shapes[address.shape as usize],
        ClipSource::Lottie(artwork) => {
            &mut Arc::make_mut(artwork).layers[address.layer as usize].shapes
                [address.shape as usize]
        }
        _ => unreachable!("source checked before mutation"),
    };
    let paint = if address.stroke {
        &mut shape.stroke.as_mut().expect("existing stroke").paint
    } else {
        &mut shape.fill.as_mut().expect("existing fill").paint
    };
    paint.override_color = color;
    Ok(())
}
pub(super) fn apply(timeline: &mut Timeline, edit: &Edit) -> ct_model::EditResult<EditResult> {
    Ok(match edit {
        Edit::SetArtworkPaint {
            clip,
            layer_index,
            shape_index,
            stroke,
            color,
        } => {
            write(
                timeline,
                ClipId(clip.0),
                Address {
                    layer: layer_index.0,
                    shape: shape_index.0,
                    stroke: *stroke,
                },
                Some(*color),
            )?;
            EditResult::SetArtworkPaint { clip: *clip }
        }
        Edit::ResetArtworkPaint {
            clip,
            layer_index,
            shape_index,
            stroke,
        } => {
            write(
                timeline,
                ClipId(clip.0),
                Address {
                    layer: layer_index.0,
                    shape: shape_index.0,
                    stroke: *stroke,
                },
                None,
            )?;
            EditResult::ResetArtworkPaint { clip: *clip }
        }
        _ => unreachable!("artwork paint edit"),
    })
}

fn same_shapes(a: &[SvgShape], b: &[SvgShape]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            [false, true].into_iter().all(|stroke| {
                paint(a, stroke).map(|p| p.override_color)
                    == paint(b, stroke).map(|p| p.override_color)
            })
        })
}
pub(super) fn same(a: &Timeline, b: &Timeline) -> bool {
    // The complete owned family is every saved fill/stroke override slot. Other
    // source geometry/animation and legacy float bits are never written here.
    a.tracks.len() == b.tracks.len()
        && a.tracks.iter().zip(&b.tracks).all(|(a, b)| {
            a.id == b.id
                && a.clips.len() == b.clips.len()
                && a.clips.iter().zip(&b.clips).all(|(a, b)| {
                    a.id == b.id
                        && match (&a.source, &b.source) {
                            (ClipSource::Svg(a), ClipSource::Svg(b)) => {
                                same_shapes(&a.shapes, &b.shapes)
                            }
                            (ClipSource::Lottie(a), ClipSource::Lottie(b)) => {
                                a.layers.len() == b.layers.len()
                                    && a.layers
                                        .iter()
                                        .zip(&b.layers)
                                        .all(|(a, b)| same_shapes(&a.shapes, &b.shapes))
                            }
                            (a, b) => std::mem::discriminant(a) == std::mem::discriminant(b),
                        }
                })
        })
}

#[cfg(test)]
#[path = "artwork_paint/tests.rs"]
mod tests;
