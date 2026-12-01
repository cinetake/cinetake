//! Two self-contained stop properties, without CSS error recovery or inheritance.
use super::{Node, Result, color, number};

pub(super) fn parse(node: Node<'_, '_>) -> Result<([u8; 4], Option<f64>)> {
    // Validate every supplied attribute before inline overrides. A later valid
    // value cannot launder an unsupported earlier attribute/declaration.
    let mut rgb = node.attribute("stop-color").map(stop_color).transpose()?;
    let mut opacity = node
        .attribute("stop-opacity")
        .map(stop_opacity)
        .transpose()?
        .unwrap_or(1.0);
    if let Some(style) = node.attribute("style") {
        for (index, declaration) in style
            .split(';')
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .enumerate()
        {
            if index >= 16 {
                return Err("SVG gradient stop style exceeds 16 declarations".into());
            }
            let (key, value) = declaration
                .split_once(':')
                .ok_or("Malformed SVG gradient stop style declaration")?;
            match key.trim() {
                "stop-color" => rgb = Some(stop_color(value)?),
                "stop-opacity" => opacity = stop_opacity(value)?,
                _ => return Err("Unsupported SVG gradient stop style property".into()),
            }
        }
    }
    let rgb = rgb.ok_or("SVG gradient stop needs explicit stop-color")?;
    Ok((rgb, (opacity != 1.0).then_some(opacity)))
}

fn stop_opacity(value: &str) -> Result<f64> {
    let opacity = number(value)?;
    if !(0.0..=1.0).contains(&opacity) {
        return Err("SVG gradient stop-opacity must be in 0..1".into());
    }
    Ok(opacity)
}

fn stop_color(value: &str) -> Result<[u8; 4]> {
    let value = value.trim();
    // Preserve the existing opaque named/RGB-only grammar. In particular, an
    // alpha color must not become opaque through u8 color quantization.
    let rgb = value.strip_prefix('#').is_some_and(|digits| {
        matches!(digits.len(), 3 | 6) && digits.bytes().all(|byte| byte.is_ascii_hexdigit())
    });
    let named = !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_alphabetic());
    if !rgb && !named {
        return Err("SVG gradient stop-color supports opaque names, #RGB or #RRGGBB only".into());
    }
    let color = color(value)?;
    if color[3] != 255 {
        return Err("SVG gradient stop colors must be opaque RGB".into());
    }
    Ok(color)
}
