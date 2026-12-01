//! Bounded nested SVG viewports with explicit visible overflow. Flattened shapes
//! retain their transforms; no nested clip, percentage or implicit sizing is lost.
use super::{
    IDENTITY, MAX_SVG_VIEWPORT, Matrix, Node, Result, aspect::Aspect, attr, length, multiply,
    numbers,
};

pub(super) fn transform(node: Node<'_, '_>) -> Result<Matrix> {
    // SVG2's non-root SVG user-agent default is hidden. Visible creates no clip
    // rectangle; all other/default policies require state absent from SvgShape.
    if node.attribute("overflow").map(str::trim) != Some("visible") {
        return Err(
            "Nested SVG requires explicit overflow=\"visible\"; viewport clipping is unsupported"
                .into(),
        );
    }
    let dimension = |key: &str| -> Result<f64> {
        let value = node
            .attribute(key)
            .ok_or("Nested SVG needs explicit width and height")?;
        let value = length(value)?;
        if value <= 0.0 || value > f64::from(MAX_SVG_VIEWPORT) {
            return Err("Nested SVG dimensions must be positive and at most 8192".into());
        }
        Ok(value)
    };
    let viewport = [dimension("width")?, dimension("height")?];
    let aspect = Aspect::parse(
        node.attribute("preserveAspectRatio")
            .unwrap_or("xMidYMid meet"),
    )?;
    let view = node
        .attribute("viewBox")
        .map(|text| -> Result<[f64; 4]> {
            let values = numbers(text, 4)?;
            if values.len() != 4 || values[2] <= 0.0 || values[3] <= 0.0 {
                return Err("Nested SVG viewBox needs four values and positive size".into());
            }
            Ok([values[0], values[1], values[2], values[3]])
        })
        .transpose()?;
    let mapping = match view {
        Some(view) => {
            let mapping = aspect.transform_dimensions(viewport, view)?;
            if mapping[0] <= 0.0 || mapping[3] <= 0.0 {
                return Err("Nested SVG viewBox scale is numerically unresolvable".into());
            }
            mapping
        }
        None => IDENTITY,
    };
    // Without viewBox the child user coordinates keep their scale. Width/height
    // still define the viewport, but visible overflow contributes no clipping.
    multiply(
        [
            1.0,
            0.0,
            0.0,
            1.0,
            attr(node, "x", 0.0)?,
            attr(node, "y", 0.0)?,
        ],
        mapping,
    )
}
