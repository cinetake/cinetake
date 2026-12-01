//! Smooth canvas paths and animatable perspective corners.

use crate::{Animatable, Easing, Time};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MotionPath {
    /// Offsets from the canvas centre; the curve passes through every point.
    pub points: Vec<[f32; 2]>,
    pub progress: Animatable<f32>,
}

impl MotionPath {
    pub fn new(points: Vec<[f32; 2]>, duration: Time) -> Self {
        let mut progress = Animatable::constant(0.0);
        progress.set_at(Time::ZERO, 0.0, true);
        progress.set_at(duration.max(Time(1)), 1.0, true);
        Self { points, progress }
    }
    pub fn set_easing(&mut self, easing: Easing) {
        for key in &mut self.progress.keyframes {
            key.easing = easing;
        }
    }
    pub fn at(&self, local: Time) -> [f32; 2] {
        self.point(self.progress.at(local))
    }
    /// Catmull-Rom interpolation with repeated endpoints.
    pub fn point(&self, progress: f32) -> [f32; 2] {
        match self.points.as_slice() {
            [] => return [0.0; 2],
            [point] => return *point,
            _ => {}
        }
        let position = progress.clamp(0.0, 1.0) * (self.points.len() - 1) as f32;
        let i = (position.floor() as usize).min(self.points.len() - 2);
        let t = position - i as f32;
        let [a, b, c, d] = [
            self.points[i.saturating_sub(1)],
            self.points[i],
            self.points[i + 1],
            self.points[(i + 2).min(self.points.len() - 1)],
        ];
        std::array::from_fn(|axis| {
            0.5 * ((2.0 * b[axis])
                + (-a[axis] + c[axis]) * t
                + (2.0 * a[axis] - 5.0 * b[axis] + 4.0 * c[axis] - d[axis]) * t * t
                + (-a[axis] + 3.0 * b[axis] - 3.0 * c[axis] + d[axis]) * t * t * t)
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CornerPin {
    /// Unit-square corner positions: top-left, top-right, bottom-right, bottom-left.
    pub points: [Animatable<[f32; 2]>; 4],
}

impl Default for CornerPin {
    fn default() -> Self {
        Self {
            points: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]].map(Animatable::constant),
        }
    }
}

impl CornerPin {
    pub fn at(&self, local: Time) -> [[f32; 2]; 4] {
        std::array::from_fn(|i| self.points[i].at(local))
    }
}
