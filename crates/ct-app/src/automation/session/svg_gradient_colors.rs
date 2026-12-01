//! Borrow exactly one addressed saved SVG gradient's requested stop slice.
use super::*;
use ct_model::ClipSource;

impl Session {
    pub(super) fn inspect_svg_gradient_stops(
        &self,
        app: &EditorApp,
        clip: U64,
        shape_index: U64,
        stroke: bool,
        offset: u64,
        limit: u32,
    ) -> Result<Outcome, Failure> {
        if clip.0 == 0 || !(1..=MAX_PAGE).contains(&limit) {
            return Err(Failure::new(
                Code::InvalidRequest,
                "gradient stop pages require positive clip and limit1..64",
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
        let ClipSource::Svg(artwork) = &saved.source else {
            return Err(Failure::new(Code::NotFound, "saved SVG gradient is absent"));
        };
        let shape = usize::try_from(shape_index.0)
            .ok()
            .and_then(|index| artwork.shapes.get(index))
            .ok_or_else(|| Failure::new(Code::NotFound, "saved SVG shape is absent"))?;
        let paint = if stroke {
            shape.stroke.map(|value| value.paint)
        } else {
            shape.fill.map(|value| value.paint)
        };
        let gradient = paint
            .and_then(|value| value.gradient)
            .and_then(|index| artwork.gradients.get(index))
            .ok_or_else(|| Failure::new(Code::NotFound, "saved SVG gradient is absent"))?;
        let stops = gradient.stops();
        let total_count = stops.len() as u64;
        let slice = usize::try_from(offset)
            .ok()
            .and_then(|start| stops.get(start..))
            .unwrap_or(&[]);
        let stops: Vec<_> = slice
            .iter()
            .take(limit as usize)
            .enumerate()
            .map(|(index, stop)| {
                Ok(SvgGradientStopInfo {
                    stop_index: U64(offset.checked_add(index as u64).ok_or_else(|| {
                        Failure::new(
                            Code::ResourceLimit,
                            "gradient stop index cannot be represented",
                        )
                    })?),
                    original: stop.original,
                    override_color: stop.override_color,
                })
            })
            .collect::<Result<_, Failure>>()?;
        let next_offset = offset
            .checked_add(stops.len() as u64)
            .filter(|next| *next < total_count)
            .map(U64);
        Ok(Outcome::SvgGradientStopsInfo {
            inspection: SvgGradientStopsInspection {
                document: self.document_ref(app),
                clip,
                shape_index,
                stroke,
                total_count: U64(total_count),
                stops,
                next_offset,
            },
        })
    }
}

#[cfg(test)]
#[path = "svg_gradient_colors/tests.rs"]
mod tests;
