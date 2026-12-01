//! Converts recorded freehand vertices and timing into the existing clip primitives.
use super::{Drawing, DrawingTool};
use crate::annotation::{Annotation, MAX_FREEHAND_POINTS};
use crate::{Animatable, Easing, Keyframe, Time};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RecordedPoint {
    pub position: [f32; 2],
    /// Active time since pointer-down; a paused or cancelled drag is never committed.
    pub elapsed: Time,
}
impl Drawing {
    pub fn duration(&self) -> Time {
        if self.tool == DrawingTool::Pen {
            self.points.last().map_or(Time::ZERO, |p| p.elapsed)
        } else {
            Time::ZERO
        }
    }
    pub(super) fn valid_pen(&self, size: [u32; 2]) -> bool {
        (1..=MAX_FREEHAND_POINTS).contains(&self.points.len())
            && self
                .points
                .first()
                .is_some_and(|p| p.position == self.from && p.elapsed == Time::ZERO)
            && self.points.last().is_some_and(|p| p.position == self.to)
            && self.points.iter().all(|p| {
                p.elapsed >= Time::ZERO
                    && p.elapsed <= Time::from_millis(86_400_000)
                    && (0..2).all(|i| {
                        p.position[i].is_finite() && (0.0..=size[i] as f32).contains(&p.position[i])
                    })
            })
            && self.points.windows(2).all(|p| p[0].elapsed <= p[1].elapsed)
    }
    pub(super) fn pen_annotation(&self) -> (Annotation, [f32; 2], f32) {
        let mut min = self.from;
        let mut max = self.from;
        for point in &self.points {
            for axis in 0..2 {
                min[axis] = min[axis].min(point.position[axis]);
                max[axis] = max[axis].max(point.position[axis]);
            }
        }
        let center = [(min[0] + max[0]) * 0.5, (min[1] + max[1]) * 0.5];
        // Integer box dimensions avoid aspect changes in the media-fit calculation.
        let size = [
            (max[0] - min[0] + self.width + 2.0).ceil().max(1.0),
            (max[1] - min[1] + self.width + 2.0).ceil().max(1.0),
        ];
        let origin = [center[0] - size[0] * 0.5, center[1] - size[1] * 0.5];
        let points = self
            .points
            .iter()
            .map(|p| {
                [
                    ((p.position[0] - origin[0]) / size[0]).clamp(0.0, 1.0),
                    ((p.position[1] - origin[1]) / size[1]).clamp(0.0, 1.0),
                ]
            })
            .collect();
        let mut a = Annotation::freehand(points, size, self.color, self.width);
        let distance = |p: &[RecordedPoint]| {
            (p[1].position[0] - p[0].position[0]).hypot(p[1].position[1] - p[0].position[1])
        };
        let total: f32 = self.points.windows(2).map(distance).sum();
        if total > f32::EPSILON && self.duration() > Time::ZERO {
            let mut travelled = 0.0;
            let mut keyframes: Vec<Keyframe<f32>> = Vec::with_capacity(self.points.len());
            for (index, point) in self.points.iter().enumerate() {
                if index > 0 {
                    travelled += distance(&self.points[index - 1..=index]);
                }
                let key = Keyframe {
                    time: point.elapsed,
                    value: (travelled / total).clamp(0.0, 1.0),
                    easing: Easing::Linear,
                };
                if keyframes.last().is_some_and(|last| last.time == key.time) {
                    keyframes.pop();
                }
                keyframes.push(key);
            }
            a.sketch = Some(crate::sketch::Sketch {
                progress: Animatable {
                    value: 0.0,
                    keyframes,
                },
            });
        }
        (a, center, 0.0)
    }
}
