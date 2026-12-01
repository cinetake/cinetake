//! Editable freehand geometry, independent of optional drawing animation.
use super::{Annotation, AnnotationKind, LineEnd, Rgba, Stroke};
use serde::{Deserialize, Serialize};

pub const MAX_FREEHAND_POINTS: usize = 16_384;

/// Ordered vertices normalized to the annotation box; resizing preserves the path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FreehandStroke {
    pub points: Vec<[f32; 2]>,
}
impl FreehandStroke {
    pub fn valid(&self) -> bool {
        (1..=MAX_FREEHAND_POINTS).contains(&self.points.len())
            && self
                .points
                .iter()
                .flatten()
                .all(|v| v.is_finite() && (0.0..=1.0).contains(v))
    }
}
impl Annotation {
    pub fn freehand(points: Vec<[f32; 2]>, size: [f32; 2], color: Rgba, width: f32) -> Self {
        let mut result = Self::arrow(color);
        result.kind = AnnotationKind::Line {
            start: LineEnd::None,
            end: LineEnd::None,
        };
        result.size = size;
        result.style.stroke = Some(Stroke {
            color,
            width,
            dashed: false,
        });
        result.freehand = Some(Box::new(FreehandStroke { points }));
        result
    }

    pub(crate) fn validate_freehand(&self) -> Result<(), &'static str> {
        let Some(path) = &self.freehand else {
            return Ok(());
        };
        if !path.valid()
            || !matches!(
                self.kind,
                AnnotationKind::Line {
                    start: LineEnd::None,
                    end: LineEnd::None
                }
            )
            || self
                .size
                .iter()
                .any(|v| !v.is_finite() || *v <= 0.0 || *v > 16384.0 + 128.0)
            || self
                .style
                .stroke
                .is_some_and(|s| !s.width.is_finite() || !(0.0..=1000.0).contains(&s.width))
        {
            return Err("invalid freehand stroke");
        }
        Ok(())
    }
}
