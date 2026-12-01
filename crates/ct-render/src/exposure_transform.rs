//! CPU precision for canonical exposure geometry and its cropped output grids.
//!
//! General compositor Projective2 behavior remains unchanged. Only the final
//! inverse texture-sampling rows are converted to f32; no GPU f64 is required.
use crate::Projective2;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExposureTransform(pub [[f64; 3]; 3]);

impl From<Projective2> for ExposureTransform {
    fn from(value: Projective2) -> Self {
        Self(value.0.map(|row| row.map(f64::from)))
    }
}

impl ExposureTransform {
    /// Composition: first `right`, then `self`.
    pub fn then(self, right: Self) -> Self {
        Self(std::array::from_fn(|row| {
            std::array::from_fn(|column| {
                (0..3)
                    .map(|index| self.0[row][index] * right.0[index][column])
                    .sum()
            })
        }))
    }

    pub fn scaled(self, sx: f64, sy: f64) -> Self {
        let mut matrix = self.0;
        for value in &mut matrix[0] {
            *value *= sx;
        }
        for value in &mut matrix[1] {
            *value *= sy;
        }
        Self(matrix)
    }

    pub fn apply(self, point: [f64; 2]) -> Option<[f64; 2]> {
        let matrix = self.0;
        let divisor = matrix[2][0] * point[0] + matrix[2][1] * point[1] + matrix[2][2];
        if divisor == 0.0 || !divisor.is_finite() {
            return None;
        }
        let result = std::array::from_fn(|row| {
            (matrix[row][0] * point[0] + matrix[row][1] * point[1] + matrix[row][2]) / divisor
        });
        result
            .iter()
            .all(|value| value.is_finite())
            .then_some(result)
    }

    pub fn inverse(self) -> Option<Self> {
        if self.0.iter().flatten().any(|value| !value.is_finite()) {
            return None;
        }
        let [[a, b, c], [d, e, f], [g, h, i]] = self.0;
        let determinant = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
        // An absolute epsilon would wrongly reject tiny but valid normalized grids.
        // Nonrepresentable final f32 uniforms are rejected by the renderer instead.
        if determinant == 0.0 || !determinant.is_finite() {
            return None;
        }
        let result = [
            [e * i - f * h, c * h - b * i, b * f - c * e],
            [f * g - d * i, a * i - c * g, c * d - a * f],
            [d * h - e * g, b * g - a * h, a * e - b * d],
        ]
        .map(|row| row.map(|value| value / determinant));
        result
            .iter()
            .flatten()
            .all(|value| value.is_finite())
            .then_some(Self(result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn huge_grid_roundtrip_keeps_a_small_visible_tile_mapping() {
        let normalize = ExposureTransform([
            [4096.0 / 160_000_000.0, 0.0, 2048.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ]);
        let tile = ExposureTransform([[8.0, 0.0, 92.0], [0.0, 4.0, 46.0], [0.0, 0.0, 1.0]]);
        let cropped = normalize.inverse().unwrap().then(normalize.then(tile));
        for (uv, expected) in [
            ([0.0, 0.0], [92.0, 46.0]),
            ([0.5, 0.5], [96.0, 48.0]),
            ([1.0, 1.0], [100.0, 50.0]),
        ] {
            let got = cropped.apply(uv).unwrap();
            assert!(
                (got[0] - expected[0]).abs() < 1e-6 && (got[1] - expected[1]).abs() < 1e-6,
                "canonical visible tile mapping: {got:?} versus {expected:?}"
            );
        }
    }

    #[test]
    fn inverse_retains_tiny_valid_scales_and_rejects_actual_singular_or_nonfinite_matrices() {
        let tiny = ExposureTransform([[1e-8, 0.0, 0.0], [0.0, 1e-8, 0.0], [0.0, 0.0, 1.0]]);
        let point = [0.25, 0.75];
        let roundtrip = tiny
            .inverse()
            .unwrap()
            .apply(tiny.apply(point).unwrap())
            .unwrap();
        assert!((roundtrip[0] - point[0]).abs() < 1e-12);
        assert!((roundtrip[1] - point[1]).abs() < 1e-12);
        for value in [0.0, f64::NAN, f64::INFINITY] {
            assert!(ExposureTransform([[value; 3]; 3]).inverse().is_none());
        }
    }

    #[test]
    fn scaled_projective_inverse_uses_literal_trapezoid_points() {
        let transform = ExposureTransform::from(
            Projective2::quad([[20.0, 0.0], [80.0, 0.0], [100.0, 100.0], [0.0, 100.0]]).unwrap(),
        )
        .scaled(2.0, 3.0);
        for (uv, expected) in [
            ([0.0, 0.0], [40.0, 0.0]),
            ([1.0, 0.0], [160.0, 0.0]),
            ([1.0, 1.0], [200.0, 300.0]),
            ([0.0, 1.0], [0.0, 300.0]),
        ] {
            let got = transform.apply(uv).unwrap();
            assert!((got[0] - expected[0]).abs() < 1e-4 && (got[1] - expected[1]).abs() < 1e-4);
            let restored = transform.inverse().unwrap().apply(got).unwrap();
            assert!((restored[0] - uv[0]).abs() < 1e-12 && (restored[1] - uv[1]).abs() < 1e-12);
        }
    }
}
