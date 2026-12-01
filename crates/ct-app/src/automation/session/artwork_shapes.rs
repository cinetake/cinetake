//! Read only a bounded slice of one saved embedded artwork layer.
use super::*;
use ct_model::{ClipSource, svg::SvgPaint};

fn paint(value: SvgPaint) -> ArtworkPaintInfo {
    ArtworkPaintInfo {
        original: value.original,
        override_color: value.override_color,
        has_gradient: value.gradient.is_some(),
    }
}

impl Session {
    pub(super) fn inspect_artwork_shapes(
        &self,
        app: &EditorApp,
        clip: U64,
        layer_index: U64,
        offset: u64,
        limit: u32,
    ) -> Result<Outcome, Failure> {
        if clip.0 == 0 || !(1..=MAX_PAGE).contains(&limit) {
            return Err(Failure::new(
                Code::InvalidRequest,
                "artwork shapes require a positive saved clip ID and limit1..64",
            ));
        }
        let mut matching = app
            .project()
            .timeline
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .filter(|saved| saved.id.0 == clip.0);
        let saved = matching
            .next()
            .ok_or_else(|| Failure::new(Code::NotFound, "clip is absent from the current focus"))?;
        if matching.next().is_some() {
            return Err(Failure::new(
                Code::InvalidEdit,
                "focused clip identity is ambiguous",
            ));
        }
        let (layer_count, shapes) = match &saved.source {
            ClipSource::Svg(artwork) if layer_index.0 == 0 => (1, artwork.shapes.as_slice()),
            ClipSource::Lottie(artwork) => {
                let layer = usize::try_from(layer_index.0)
                    .ok()
                    .and_then(|index| artwork.layers.get(index))
                    .ok_or_else(|| Failure::new(Code::NotFound, "saved artwork layer is absent"))?;
                (artwork.layers.len() as u64, layer.shapes.as_slice())
            }
            _ => {
                return Err(Failure::new(
                    Code::NotFound,
                    "saved artwork layer is absent",
                ));
            }
        };
        let shape_count = shapes.len() as u64;
        let slice = usize::try_from(offset)
            .ok()
            .and_then(|start| shapes.get(start..))
            .unwrap_or(&[]);
        let shapes: Vec<_> = slice
            .iter()
            .take(limit as usize)
            .enumerate()
            .map(|(index, shape)| {
                Ok(ArtworkShapeInfo {
                    shape_index: U64(offset.checked_add(index as u64).ok_or_else(|| {
                        Failure::new(
                            Code::ResourceLimit,
                            "artwork shape index cannot be represented",
                        )
                    })?),
                    fill: shape.fill.map(|value| paint(value.paint)),
                    stroke: shape.stroke.map(|value| paint(value.paint)),
                })
            })
            .collect::<Result<_, Failure>>()?;
        let next_offset = offset
            .checked_add(shapes.len() as u64)
            .filter(|next| *next < shape_count)
            .map(U64);
        Ok(Outcome::ArtworkShapesInfo {
            inspection: ArtworkShapesInspection {
                document: self.document_ref(app),
                clip,
                layer_count: U64(layer_count),
                layer_index,
                shape_count: U64(shape_count),
                shapes,
                next_offset,
            },
        })
    }
}

#[cfg(test)]
#[path = "artwork_shapes/tests.rs"]
mod tests;
