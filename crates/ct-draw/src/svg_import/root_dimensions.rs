//! Only root width/height admit physical units, at CSS's fixed 96 px per inch.
use super::{MAX_SVG_VIEWPORT, Result, bounded};

const WHOLE_PIXELS: &str = "SVG viewport must have whole-pixel dimensions in 1..8192";

pub(super) fn length(text: &str) -> Result<f64> {
    let text = text.trim();
    let parsed = text
        .parse::<svgtypes::Length>()
        .map_err(|_| "Invalid SVG length")?;
    let (unit, numerator, denominator) = match parsed.unit {
        // Keep all old numeric parsing and bounds on the original path.
        svgtypes::LengthUnit::None | svgtypes::LengthUnit::Px => return super::length(text),
        svgtypes::LengthUnit::In => ("in", 96_u128, 1_u128),
        svgtypes::LengthUnit::Cm => ("cm", 4800, 127),
        svgtypes::LengthUnit::Mm => ("mm", 480, 127),
        svgtypes::LengthUnit::Pt => ("pt", 4, 3),
        svgtypes::LengthUnit::Pc => ("pc", 16, 1),
        _ => {
            return Err(
                "Root SVG dimensions support only unitless, px, in, cm, mm, pt or pc lengths"
                    .into(),
            );
        }
    };
    bounded(parsed.number)?;
    if parsed.number <= 0.0 {
        return Err(WHOLE_PIXELS.into());
    }
    let numeric = text.strip_suffix(unit).ok_or("Invalid SVG length")?;
    let (coefficient, exponent) = decimal(numeric)?;
    let mut numerator = coefficient.checked_mul(numerator).ok_or(WHOLE_PIXELS)?;
    let mut denominator = denominator;
    let magnitude = u32::try_from(exponent.unsigned_abs()).map_err(|_| WHOLE_PIXELS)?;
    let power = 10_u128.checked_pow(magnitude).ok_or(WHOLE_PIXELS)?;
    if exponent >= 0 {
        numerator = numerator.checked_mul(power).ok_or(WHOLE_PIXELS)?;
    } else {
        denominator = denominator.checked_mul(power).ok_or(WHOLE_PIXELS)?;
    }
    if !numerator.is_multiple_of(denominator) {
        return Err(WHOLE_PIXELS.into());
    }
    let pixels = numerator / denominator;
    if !(1..=u128::from(MAX_SVG_VIEWPORT)).contains(&pixels) {
        return Err(WHOLE_PIXELS.into());
    }
    // The admitted integer is <=8192, hence exactly representable as f64.
    Ok(pixels as f64)
}

fn decimal(text: &str) -> Result<(u128, i64)> {
    let (mantissa, exponent) = match text.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => {
            (mantissa, exponent.parse::<i64>().map_err(|_| WHOLE_PIXELS)?)
        }
        None => (text, 0),
    };
    // Length already validates the token; keep physical units adjacent to a
    // CSS numeric token (a decimal point must have following fractional digits).
    if mantissa.ends_with('.') {
        return Err("Invalid SVG root absolute length".into());
    }
    let fraction = mantissa
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len());
    let digits = mantissa.bytes().filter(u8::is_ascii_digit);
    let trailing = digits
        .clone()
        .rev()
        .take_while(|digit| *digit == b'0')
        .count();
    let count = digits.clone().count();
    let mut coefficient = 0_u128;
    for digit in digits.take(count - trailing) {
        coefficient = coefficient
            .checked_mul(10)
            .and_then(|value| value.checked_add(u128::from(digit - b'0')))
            .ok_or(WHOLE_PIXELS)?;
    }
    let exponent = exponent
        .checked_sub(i64::try_from(fraction).map_err(|_| WHOLE_PIXELS)?)
        .and_then(|value| value.checked_add(i64::try_from(trailing).ok()?))
        .ok_or(WHOLE_PIXELS)?;
    // No big integers or tolerance: after decimal-zero cancellation, every
    // exact 1..8192px result in these five units fits this checked arithmetic.
    Ok((coefficient, exponent))
}

#[cfg(test)]
mod tests;
