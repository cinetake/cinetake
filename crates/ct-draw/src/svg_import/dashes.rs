use super::{Result, SvgDash, bounded};

pub(super) fn array(text: &str) -> Result<Option<Vec<f64>>> {
    if text == "none" {
        return Ok(None);
    }
    let mut values = Vec::new();
    for value in svgtypes::LengthListParser::from(text) {
        if values.len() == 32 {
            return Err("SVG dash arrays support at most 32 authored lengths".into());
        }
        let value = value.map_err(|_| "Invalid SVG dash length list")?;
        if !matches!(
            value.unit,
            svgtypes::LengthUnit::None | svgtypes::LengthUnit::Px
        ) {
            return Err("SVG dash lengths support only unitless or px values".into());
        }
        values.push(bounded(value.number)?);
    }
    SvgDash::new(&values, 0.0).map_err(|error| error.to_string())?;
    Ok(Some(values))
}
