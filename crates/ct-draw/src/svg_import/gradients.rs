//! Local, explicit user-space paints. No resolver or inherited resources.
use super::{MAX_DEPTH, Node, Result, SvgArtwork, SvgPaint, color, length, local_use, number};
use ct_model::svg::{
    MAX_SVG_GRADIENT_STOPS, MAX_SVG_GRADIENTS, SvgGradient, SvgGradientSpread, SvgGradientStop,
    SvgLinearGradient, SvgRadialGradient,
};
use std::collections::HashMap;

mod stop_style;

pub(super) struct Definitions<'a> {
    indices: HashMap<&'a str, usize>,
    values: Vec<SvgGradient>,
}

impl<'a> Definitions<'a> {
    pub(super) fn new(root: Node<'a, '_>) -> Result<Self> {
        let mut definitions = Self {
            indices: HashMap::new(),
            values: Vec::new(),
        };
        for node in root.descendants().filter(|node| {
            node.has_tag_name("linearGradient") || node.has_tag_name("radialGradient")
        }) {
            let parent = node.parent().ok_or("Missing SVG gradient parent")?;
            if !parent.has_tag_name("defs") || parent.parent() != Some(root) {
                return Err(format!(
                    "SVG {} must be directly inside root-level defs",
                    node.tag_name().name()
                ));
            }
            if definitions.values.len() >= MAX_SVG_GRADIENTS {
                return Err("SVG has more than 1024 gradient definitions".into());
            }
            let gradient = definition(node, root.tag_name().namespace())?;
            let id = node
                .attribute("id")
                .ok_or("SVG gradient needs an explicit ID")?;
            // The ordinary reference inventory already rejects empty, whitespace
            // and duplicate IDs across all source kinds before this admission.
            let index = definitions.values.len();
            definitions.indices.insert(id, index);
            definitions.values.push(gradient);
        }
        Ok(definitions)
    }

    pub(super) fn index(&self, id: &str) -> Result<usize> {
        self.indices
            .get(id)
            .copied()
            .ok_or_else(|| format!("Missing or unsupported SVG gradient target: {id}"))
    }

    pub(super) fn materialize(&self, paint: &mut SvgPaint, artwork: &mut SvgArtwork) -> Result<()> {
        let Some(source) = paint.gradient else {
            return Ok(());
        };
        if artwork.gradients.len() >= MAX_SVG_GRADIENTS {
            return Err("SVG exceeds 1024 independently editable gradients".into());
        }
        let gradient = self
            .values
            .get(source)
            .ok_or("Invalid source SVG gradient index")?;
        paint.gradient = Some(artwork.gradients.len());
        artwork.gradients.push(gradient.clone());
        Ok(())
    }
}

fn attributes(node: Node<'_, '_>, allowed: &[&str]) -> Result<()> {
    for attr in node.attributes() {
        if attr.namespace().is_some() || !allowed.contains(&attr.name()) {
            return Err(format!(
                "Unsupported SVG gradient attribute on {}: {}",
                node.tag_name().name(),
                attr.name()
            ));
        }
    }
    Ok(())
}

fn definition(node: Node<'_, '_>, namespace: Option<&str>) -> Result<SvgGradient> {
    match node.tag_name().name() {
        "linearGradient" => linear(node, namespace).map(Into::into),
        "radialGradient" => radial(node, namespace).map(Into::into),
        _ => Err("Unsupported SVG gradient definition".into()),
    }
}

fn spread(node: Node<'_, '_>) -> Result<SvgGradientSpread> {
    match node
        .attribute("spreadMethod")
        .map(str::trim)
        .unwrap_or("pad")
    {
        "pad" => Ok(SvgGradientSpread::Pad),
        "reflect" => Ok(SvgGradientSpread::Reflect),
        "repeat" => Ok(SvgGradientSpread::Repeat),
        _ => Err("Unsupported SVG gradient spreadMethod".into()),
    }
}

fn linear(node: Node<'_, '_>, namespace: Option<&str>) -> Result<SvgLinearGradient> {
    if node.tag_name().namespace() != namespace {
        return Err("Foreign SVG element namespaces are unsupported".into());
    }
    attributes(
        node,
        &[
            "id",
            "gradientUnits",
            "x1",
            "y1",
            "x2",
            "y2",
            "spreadMethod",
            "gradientTransform",
        ],
    )?;
    if node.attribute("gradientUnits").map(str::trim) != Some("userSpaceOnUse") {
        return Err("SVG linearGradient requires explicit gradientUnits=\"userSpaceOnUse\"".into());
    }
    let spread = spread(node)?;
    let coordinate = |key| -> Result<f64> {
        length(
            node.attribute(key)
                .ok_or("SVG linearGradient needs explicit x1/y1/x2/y2")?,
        )
    };
    let mut gradient = SvgLinearGradient {
        start: [coordinate("x1")?, coordinate("y1")?],
        end: [coordinate("x2")?, coordinate("y2")?],
        stops: stops(node, namespace)?,
        spread,
    };
    gradient.validate().map_err(|error| error.to_string())?;
    let matrix = node
        .attribute("gradientTransform")
        .map(super::transform)
        .transpose()?
        .unwrap_or(super::IDENTITY);
    if matrix != super::IDENTITY {
        transform_linear(&mut gradient, matrix)?;
    }
    Ok(gradient)
}

/// Bake the transformed scalar ramp, not the two transformed endpoints. Under
/// shear/nonuniform scale the ramp normal follows the inverse transpose.
fn transform_linear(gradient: &mut SvgLinearGradient, matrix: super::Matrix) -> Result<()> {
    let [a, b, c, d, x, y] = matrix;
    let determinant = a * d - b * c;
    if determinant == 0.0 || !determinant.is_finite() {
        return Err("Singular SVG linearGradient gradientTransform".into());
    }
    let vector = [
        gradient.end[0] - gradient.start[0],
        gradient.end[1] - gradient.start[1],
    ];
    let length = vector[0].hypot(vector[1]);
    let unit = vector.map(|value| value / length);
    let q = [
        (d * unit[0] - b * unit[1]) / determinant / length,
        (a * unit[1] - c * unit[0]) / determinant / length,
    ];
    let norm = q[0].hypot(q[1]);
    if norm == 0.0 || !norm.is_finite() {
        return Err("Unrepresentable SVG linearGradient gradientTransform".into());
    }
    let [sx, sy] = gradient.start;
    gradient.start = [a * sx + c * sy + x, b * sx + d * sy + y];
    gradient.end = [
        gradient.start[0] + (q[0] / norm) / norm,
        gradient.start[1] + (q[1] / norm) / norm,
    ];
    gradient.validate().map_err(|error| error.to_string())
}

fn radial(node: Node<'_, '_>, namespace: Option<&str>) -> Result<SvgRadialGradient> {
    if node.tag_name().namespace() != namespace {
        return Err("Foreign SVG element namespaces are unsupported".into());
    }
    attributes(
        node,
        &[
            "id",
            "gradientUnits",
            "cx",
            "cy",
            "r",
            "fx",
            "fy",
            "fr",
            "spreadMethod",
        ],
    )?;
    if node.attribute("gradientUnits").map(str::trim) != Some("userSpaceOnUse") {
        return Err("SVG radialGradient requires explicit gradientUnits=\"userSpaceOnUse\"".into());
    }
    let coordinate = |key| -> Result<f64> {
        length(
            node.attribute(key)
                .ok_or("SVG radialGradient needs explicit cx/cy/r")?,
        )
    };
    let center = [coordinate("cx")?, coordinate("cy")?];
    let radius = coordinate("r")?;
    if radius <= 0.0 {
        return Err("SVG radialGradient radius must be positive".into());
    }
    let focal = [
        node.attribute("fx")
            .map(length)
            .transpose()?
            .unwrap_or(center[0]),
        node.attribute("fy")
            .map(length)
            .transpose()?
            .unwrap_or(center[1]),
    ];
    if node
        .attribute("fr")
        .map(length)
        .transpose()?
        .is_some_and(|value| value != 0.0)
    {
        return Err("Only zero SVG radialGradient focal radius is supported".into());
    }
    let gradient = SvgRadialGradient {
        center,
        radius,
        focal: (focal != center).then_some(focal),
        spread: spread(node)?,
        stops: stops(node, namespace)?,
    };
    gradient.validate().map_err(|error| error.to_string())?;
    Ok(gradient)
}

fn stops(node: Node<'_, '_>, namespace: Option<&str>) -> Result<Vec<SvgGradientStop>> {
    let mut stops = Vec::new();
    for child in node.children() {
        if child.is_element() {
            if !child.has_tag_name("stop") || child.tag_name().namespace() != namespace {
                return Err(format!(
                    "SVG {} supports direct stop children only",
                    node.tag_name().name()
                ));
            }
            if stops.len() >= MAX_SVG_GRADIENT_STOPS {
                return Err(format!(
                    "SVG {} supports 2..8 stops",
                    node.tag_name().name()
                ));
            }
            stops.push(stop(child)?);
        } else if child.is_text() && !child.text().unwrap_or("").trim().is_empty() {
            return Err("SVG gradient text is unsupported".into());
        }
    }
    Ok(stops)
}

fn stop(node: Node<'_, '_>) -> Result<SvgGradientStop> {
    attributes(node, &["offset", "stop-color", "stop-opacity", "style"])?;
    if node.children().any(|child| {
        child.is_element() || (child.is_text() && !child.text().unwrap_or("").trim().is_empty())
    }) {
        return Err("SVG gradient stop content is unsupported".into());
    }
    let (original, opacity) = stop_style::parse(node)?;
    let offset = node
        .attribute("offset")
        .ok_or("SVG gradient stop needs an explicit offset")?
        .trim();
    let offset = if let Some(percent) = offset.strip_suffix('%') {
        if !super::object_opacity::percentage_number(percent) {
            return Err("Invalid adjacent SVG gradient stop percentage".into());
        }
        number(percent)? / 100.0
    } else {
        number(offset)?
    };
    Ok(SvgGradientStop {
        offset,
        original,
        override_color: None,
        opacity,
    })
}

pub(super) fn visit<'a, 'input>(
    node: Node<'a, 'input>,
    depth: usize,
    work: &mut local_use::Work<'_, 'a, 'input>,
) -> Result<()> {
    if depth + 1 > MAX_DEPTH {
        return Err("SVG nesting exceeds 32 levels".into());
    }
    for child in node.children().filter(Node::is_element) {
        work.enter(child)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
