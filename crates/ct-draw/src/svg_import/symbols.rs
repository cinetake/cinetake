//! Explicit visible-overflow symbol viewports; no hidden clipping is flattened.
use super::{IDENTITY, MAX_SVG_VIEWPORT, Matrix, Node, Result, aspect::Aspect, length, numbers};

fn dimension(node: Node<'_, '_>, key: &str) -> Result<Option<f64>> {
    node.attribute(key)
        .map(|text| {
            let value = length(text)?;
            if value <= 0.0 || value > f64::from(MAX_SVG_VIEWPORT) {
                return Err("SVG symbol dimensions must be positive and at most 8192".into());
            }
            Ok(value)
        })
        .transpose()
}

fn view_box(node: Node<'_, '_>) -> Result<Option<[f64; 4]>> {
    node.attribute("viewBox")
        .map(|text| {
            let values = numbers(text, 4)?;
            if values.len() != 4 || values[2] <= 0.0 || values[3] <= 0.0 {
                return Err("SVG symbol viewBox needs four values and positive size".into());
            }
            Ok([values[0], values[1], values[2], values[3]])
        })
        .transpose()
}

pub(super) fn validate(node: Node<'_, '_>) -> Result<()> {
    // SVG 2 5.4.2 gives symbol a hidden overflow default. Existing SvgShape
    // has no per-instance clip, so accepting that default would lose meaning.
    if node.attribute("overflow").map(str::trim) != Some("visible") {
        return Err(
            "SVG symbols require explicit overflow=\"visible\"; symbol viewport clipping is unsupported"
                .into(),
        );
    }
    dimension(node, "width")?;
    dimension(node, "height")?;
    view_box(node)?;
    Aspect::parse(
        node.attribute("preserveAspectRatio")
            .unwrap_or("xMidYMid meet"),
    )?;
    Ok(())
}

pub(super) fn instance_transform(
    instance: Node<'_, '_>,
    target: Node<'_, '_>,
) -> Result<Option<Matrix>> {
    if !target.has_tag_name("symbol") {
        if instance.has_attribute("width") || instance.has_attribute("height") {
            return Err("SVG use width/height require a supported symbol target".into());
        }
        return Ok(None);
    }
    // Explicit use dimensions override each corresponding symbol dimension.
    // Auto/percentages and implicit 100% viewport sizing stay outside this subset.
    let width = dimension(instance, "width")?
        .or(dimension(target, "width")?)
        .ok_or("SVG symbol use needs an explicit width on use or symbol")?;
    let height = dimension(instance, "height")?
        .or(dimension(target, "height")?)
        .ok_or("SVG symbol use needs an explicit height on use or symbol")?;
    let aspect = Aspect::parse(
        target
            .attribute("preserveAspectRatio")
            .unwrap_or("xMidYMid meet"),
    )?;
    Ok(Some(match view_box(target)? {
        Some(view) => aspect.transform_dimensions([width, height], view)?,
        None => IDENTITY,
    }))
}
