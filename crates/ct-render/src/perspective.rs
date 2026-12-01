//! Homographies for four-corner pinning, independent of the raster resolution.

use crate::Affine2;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Projective2(pub [[f32; 3]; 3]);

impl Projective2 {
    pub fn affine(t: Affine2) -> Self {
        Self([[t.a, t.c, t.tx], [t.b, t.d, t.ty], [0.0, 0.0, 1.0]])
    }

    /// Maps the unit square to a convex quadrilateral in clockwise drawing order.
    /// Degenerate or crossed corners have no usable perspective transform.
    pub fn quad(points: [[f32; 2]; 4]) -> Option<Self> {
        if points.iter().flatten().any(|v| !v.is_finite()) {
            return None;
        }
        let cross = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| {
            (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0])
        };
        let turns = std::array::from_fn::<_, 4, _>(|i| {
            cross(points[i], points[(i + 1) % 4], points[(i + 2) % 4])
        });
        if !(turns.iter().all(|v| *v > 1e-6) || turns.iter().all(|v| *v < -1e-6)) {
            return None;
        }
        let [a, b, c, d] = points;
        let dx = a[0] - b[0] + c[0] - d[0];
        let dy = a[1] - b[1] + c[1] - d[1];
        let (g, h) = if dx.abs() + dy.abs() < 1e-6 {
            (0.0, 0.0)
        } else {
            let (dx1, dx2, dy1, dy2) = (b[0] - c[0], d[0] - c[0], b[1] - c[1], d[1] - c[1]);
            let det = dx1 * dy2 - dx2 * dy1;
            if det.abs() < 1e-9 {
                return None;
            }
            ((dx * dy2 - dx2 * dy) / det, (dx1 * dy - dx * dy1) / det)
        };
        let result = Self([
            [b[0] - a[0] + g * b[0], d[0] - a[0] + h * d[0], a[0]],
            [b[1] - a[1] + g * b[1], d[1] - a[1] + h * d[1], a[1]],
            [g, h, 1.0],
        ]);
        let denominators = [1.0, 1.0 + g, 1.0 + g + h, 1.0 + h];
        denominators.iter().all(|v| *v > 1e-6).then_some(result)
    }

    pub fn apply(self, p: [f32; 2]) -> Option<[f32; 2]> {
        let m = self.0;
        let w = m[2][0] * p[0] + m[2][1] * p[1] + m[2][2];
        if w.abs() < 1e-8 {
            return None;
        }
        Some([
            (m[0][0] * p[0] + m[0][1] * p[1] + m[0][2]) / w,
            (m[1][0] * p[0] + m[1][1] * p[1] + m[1][2]) / w,
        ])
    }

    /// Composition: first `right`, then `self`.
    pub fn then(self, right: Self) -> Self {
        Self(std::array::from_fn(|r| {
            std::array::from_fn(|c| (0..3).map(|k| self.0[r][k] * right.0[k][c]).sum())
        }))
    }

    pub fn inverse(self) -> Option<Self> {
        let m = self.0;
        let [[a, b, c], [d, e, f], [g, h, i]] = m;
        let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
        if det.abs() < 1e-10 {
            return None;
        }
        Some(Self(
            [
                [e * i - f * h, c * h - b * i, b * f - c * e],
                [f * g - d * i, a * i - c * g, c * d - a * f],
                [d * h - e * g, b * g - a * h, a * e - b * d],
            ]
            .map(|row| row.map(|v| v / det)),
        ))
    }

    pub fn scaled(self, sx: f32, sy: f32) -> Self {
        let mut m = self.0;
        for v in &mut m[0] {
            *v *= sx;
        }
        for v in &mut m[1] {
            *v *= sy;
        }
        Self(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn corners_and_inverse_match_reference_trapezoid() {
        let corners = [[20.0, 0.0], [80.0, 0.0], [100.0, 100.0], [0.0, 100.0]];
        let h = Projective2::quad(corners).unwrap();
        for (p, q) in [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
            .into_iter()
            .zip(corners)
        {
            let result = h.apply(p).unwrap();
            assert!((result[0] - q[0]).abs() < 1e-4 && (result[1] - q[1]).abs() < 1e-4);
        }
        let point = [0.4, 0.7];
        let back = h.inverse().unwrap().apply(h.apply(point).unwrap()).unwrap();
        assert!((back[0] - point[0]).abs() < 1e-5 && (back[1] - point[1]).abs() < 1e-5);
        assert!(Projective2::quad([[0.0, 0.0], [1.0, 1.0], [1.0, 0.0], [0.0, 1.0]]).is_none());
    }
}
