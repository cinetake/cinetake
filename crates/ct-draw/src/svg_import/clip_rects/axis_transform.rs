//! Exact axis-preserving clipPath transforms baked into the existing rectangle.
use super::super::{IDENTITY, bounded, multiply, transform};
use super::{Result, SvgClipRect};

pub(super) fn bake(rect: [f64; 4], parent: Option<&str>, child: Option<&str>) -> Result<[f64; 4]> {
    // Admission is required before mapping, even if an unsafe source rectangle
    // could otherwise be moved/scaled back inside the output bounds.
    SvgClipRect { shape: 0, rect }
        .validate()
        .map_err(|error| error.to_string())?;
    let matrix = match (parent, child) {
        (None, None) => return Ok(rect),
        (Some(authored), None) | (None, Some(authored)) => transform(authored)?,
        (Some(parent), Some(child)) => multiply(transform(parent)?, transform(child)?)?,
    };
    let [a, b, c, d, e, f] = matrix;
    let diagonal = b == 0.0 && c == 0.0 && a != 0.0 && d != 0.0;
    let antidiagonal = a == 0.0 && d == 0.0 && b != 0.0 && c != 0.0;
    if !diagonal && !antidiagonal {
        return Err("SVG clipPath transform must be nonzero and exactly axis-aligned".into());
    }
    if matrix == IDENTITY {
        return Ok(rect); // Preserve old stored numbers, including negative zero.
    }
    let [x, y, width, height] = rect;
    // Each admitted matrix has exactly one nonzero entry per axis. Omitting
    // zero products preserves the old diagonal arithmetic and signed zeros.
    let point = |x, y| -> Result<[f64; 2]> {
        if diagonal {
            Ok([bounded(a * x + e)?, bounded(d * y + f)?])
        } else {
            Ok([bounded(c * y + e)?, bounded(b * x + f)?])
        }
    };
    let corners = [
        point(x, y)?,
        point(x + width, y)?,
        point(x, y + height)?,
        point(x + width, y + height)?,
    ];
    let result = if diagonal {
        // Retain the original endpoint calculations for every old diagonal case.
        let [x0, y0] = corners[0];
        let [x1, y1] = corners[3];
        [x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs()]
    } else {
        let [min_x, min_y, max_x, max_y] = corners.iter().skip(1).fold(
            [corners[0][0], corners[0][1], corners[0][0], corners[0][1]],
            |[min_x, min_y, max_x, max_y], [x, y]| {
                [min_x.min(*x), min_y.min(*y), max_x.max(*x), max_y.max(*y)]
            },
        );
        [min_x, min_y, max_x - min_x, max_y - min_y]
    };
    SvgClipRect {
        shape: 0,
        rect: result,
    }
    .validate()
    .map_err(|error| error.to_string())?;
    Ok(result)
}

#[cfg(test)]
#[path = "quarter_turn_tests.rs"]
mod quarter_turn_tests;
