//! Owned leaf-local rectangle clips; no resource lookup or geometry widening.
use super::{MAX_COMPONENT, MAX_SVG_SHAPES, MAX_SVG_VIEWPORT, MAX_TRANSFORMED, SvgError};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SvgClipRect {
    pub shape: usize,
    /// Local x/y/width/height, before the referenced shape's accumulated affine.
    pub rect: [f64; 4],
}

impl SvgClipRect {
    pub fn validate(&self) -> Result<(), SvgError> {
        let [x, y, width, height] = self.rect;
        if !self.rect.iter().all(|value| value.abs() <= MAX_COMPONENT)
            || width <= 0.0
            || height <= 0.0
            || (x + width).abs() > MAX_COMPONENT
            || (y + height).abs() > MAX_COMPONENT
        {
            return Err(SvgError("clip rectangle geometry"));
        }
        let [left, top, right, bottom] = [x, y, x + width, y + height].map(|value| value as f32);
        if ![left, top, right, bottom]
            .iter()
            .all(|value| value.is_finite())
            || right <= left
            || bottom <= top
        {
            return Err(SvgError("collapsed clip rectangle"));
        }
        Ok(())
    }

    pub(super) fn validate_for_shape(
        &self,
        transform: [f64; 6],
        viewport: [u32; 2],
    ) -> Result<(), SvgError> {
        self.validate()?;
        if !transform.iter().all(|value| value.abs() <= MAX_COMPONENT)
            || viewport
                .iter()
                .any(|value| !(1..=MAX_SVG_VIEWPORT).contains(value))
        {
            return Err(SvgError("clip rectangle transform"));
        }
        let [x, y, width, height] = self.rect;
        let local = [
            [x, y],
            [x + width, y],
            [x + width, y + height],
            [x, y + height],
        ];
        let [a, b, c, d, e, f] = transform;
        if local.iter().any(|[x, y]| {
            (a * x + c * y + e).abs() > MAX_TRANSFORMED
                || (b * x + d * y + f).abs() > MAX_TRANSFORMED
        }) {
            return Err(SvgError("transformed clip rectangle bounds"));
        }
        let [a, b, c, d, e, f] = transform.map(|value| value as f32);
        let local = local.map(|point| point.map(|value| value as f32));
        // Conservatively include the existing minimum/maximum raster row scales.
        // No image allocation, extra epsilon, or change to unclipped solid paths.
        for width in [1, MAX_SVG_VIEWPORT] {
            for height in [1, MAX_SVG_VIEWPORT] {
                let sx = width as f32 / viewport[0] as f32;
                let sy = height as f32 / viewport[1] as f32;
                let matrix = [a * sx, b * sy, c * sx, d * sy, e * sx, f * sy];
                if !inverse_finite(matrix) {
                    return Err(SvgError("clip rectangle inverse"));
                }
                let [a, b, c, d, e, f] = matrix;
                let points = local.map(|[x, y]| [x * a + y * c + e, x * b + y * d + f]);
                if !noncollapsed(points) {
                    return Err(SvgError("collapsed transformed clip rectangle"));
                }
            }
        }
        Ok(())
    }
}

fn noncollapsed(points: [[f32; 2]; 4]) -> bool {
    if !points.iter().flatten().all(|value| value.is_finite())
        || (0..4).any(|index| points[index] == points[(index + 1) % 4])
    {
        return false;
    }
    let [[x, y], [right_x, right_y], _, [bottom_x, bottom_y]] = points.map(|p| p.map(f64::from));
    (right_x - x) * (bottom_y - y) - (right_y - y) * (bottom_x - x) != 0.0
}

fn inverse_finite([a, b, c, d, e, f]: [f32; 6]) -> bool {
    if ![a, b, c, d, e, f].iter().all(|value| value.is_finite()) {
        return false;
    }
    if b == 0.0 && c == 0.0 {
        let x = 1.0 / a;
        let y = 1.0 / d;
        return [x, y, -e * x, -f * y].iter().all(|value| value.is_finite());
    }
    let [a, b, c, d, e, f] = [a, b, c, d, e, f].map(f64::from);
    let determinant = a * d - b * c;
    // Match the pinned backend's existing general-affine inverse cutoff exactly.
    // Scale/translation uses its separate finite-inverse path above.
    let cutoff = (1.0_f32 / 4096.0).powi(3);
    if (determinant as f32).abs() <= cutoff {
        return false;
    }
    let inverse = 1.0 / determinant;
    [
        d * inverse,
        -b * inverse,
        -c * inverse,
        a * inverse,
        (c * f - d * e) * inverse,
        (b * e - a * f) * inverse,
    ]
    .iter()
    .all(|value| (*value as f32).is_finite())
}

pub(super) fn deserialize_rects<'de, D: serde::Deserializer<'de>>(
    de: D,
) -> Result<Vec<SvgClipRect>, D::Error> {
    struct Rectangles;
    impl<'de> serde::de::Visitor<'de> for Rectangles {
        type Value = Vec<SvgClipRect>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("at most 512 SVG clip rectangles")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            use serde::de::Error;
            if seq.size_hint().is_some_and(|count| count > MAX_SVG_SHAPES) {
                return Err(A::Error::custom("SVG clip rectangle count"));
            }
            let mut rectangles =
                Vec::with_capacity(seq.size_hint().unwrap_or(0).min(MAX_SVG_SHAPES));
            while rectangles.len() < MAX_SVG_SHAPES {
                match seq.next_element::<SvgClipRect>()? {
                    Some(rect) => rectangles.push(rect),
                    None => return Ok(rectangles),
                }
            }
            if seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
                return Err(A::Error::custom("SVG clip rectangle count"));
            }
            Ok(rectangles)
        }
    }
    de.deserialize_seq(Rectangles)
}

#[cfg(test)]
#[path = "clip_rect/tests.rs"]
mod tests;
