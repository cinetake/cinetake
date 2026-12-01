//! Physical capture-region geometry, independent of the native capture backend.

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RegionError {
    #[error("capture region must have even dimensions of at least two pixels and fit the display")]
    InvalidRectangle,
    #[error("display geometry is invalid or outside the supported desktop coordinates")]
    InvalidMonitor,
    #[error("display or selection scale is invalid")]
    InvalidScale,
    #[error("the selected display is disconnected or its identity is ambiguous")]
    MissingMonitor,
    #[error("the selected display changed; select the capture region again")]
    ChangedMonitor,
}

/// A physical display snapshot. `id` is a backend device identity, never a friendly label
/// or enumeration position. Desktop origins may be negative on multi-monitor systems.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monitor {
    pub id: String,
    pub origin: [i32; 2],
    pub size: [u32; 2],
}

impl Monitor {
    fn validate(&self) -> Result<(), RegionError> {
        if self.id.is_empty()
            || self.size.iter().any(|size| *size < 2)
            || self
                .origin
                .into_iter()
                .zip(self.size)
                .any(|(origin, size)| i64::from(origin) + i64::from(size) > i64::from(i32::MAX))
        {
            return Err(RegionError::InvalidMonitor);
        }
        Ok(())
    }

    /// Overlay-local egui points to physical desktop pixels. The caller supplies
    /// `ctx.pixels_per_point()`, including both the native DPI and egui zoom factor.
    pub fn to_desktop(
        &self,
        point: [f64; 2],
        pixels_per_point: f64,
    ) -> Result<[f64; 2], RegionError> {
        self.validate()?;
        scale_valid(point, pixels_per_point)?;
        let result = std::array::from_fn(|axis| {
            f64::from(self.origin[axis]) + point[axis] * pixels_per_point
        });
        finite(result)?;
        Ok(result)
    }

    /// Physical desktop pixels to overlay-local egui points. Translation precedes
    /// scaling: a negative desktop origin is not itself a logical coordinate.
    pub fn to_points(
        &self,
        point: [f64; 2],
        pixels_per_point: f64,
    ) -> Result<[f64; 2], RegionError> {
        self.validate()?;
        scale_valid(point, pixels_per_point)?;
        let result = std::array::from_fn(|axis| {
            (point[axis] - f64::from(self.origin[axis])) / pixels_per_point
        });
        finite(result)?;
        Ok(result)
    }

    /// A drag stays on this display. Edges snap within a screen-point tolerance.
    /// Fractional edges cover whole pixels; odd extents lose the farthest one pixel,
    /// so the indicated origin is exactly the origin used by the cursor and encoder.
    pub fn drag(
        &self,
        start: [f64; 2],
        end: [f64; 2],
        pixels_per_point: f64,
        snap_points: f64,
    ) -> Result<Selection, RegionError> {
        self.validate()?;
        scale_valid(start, pixels_per_point)?;
        scale_valid(end, pixels_per_point)?;
        if !snap_points.is_finite() || snap_points < 0.0 {
            return Err(RegionError::InvalidScale);
        }
        let tolerance = snap_points * pixels_per_point;
        if !tolerance.is_finite() {
            return Err(RegionError::InvalidScale);
        }
        let mut rect = [0; 4];
        for axis in 0..2 {
            let a = start[axis] * pixels_per_point;
            let b = end[axis] * pixels_per_point;
            if !a.is_finite() || !b.is_finite() {
                return Err(RegionError::InvalidScale);
            }
            let size = f64::from(self.size[axis]);
            let edge = |value: f64| {
                let value = value.clamp(0.0, size);
                if value <= tolerance && value <= size - value {
                    0.0
                } else if size - value <= tolerance {
                    size
                } else {
                    value
                }
            };
            let lower = integer_boundary(edge(a.min(b))).floor() as u32;
            let upper = integer_boundary(edge(a.max(b))).ceil() as u32;
            rect[axis] = lower;
            rect[axis + 2] = (upper - lower) & !1;
        }
        Selection::new(self.clone(), rect)
    }

    /// Centered physical-pixel preset, clamped to this display and rounded down to
    /// even dimensions. Numeric input instead uses `Selection::new` for strict validation.
    pub fn preset(&self, size: [u32; 2]) -> Result<Selection, RegionError> {
        self.validate()?;
        let width = size[0].min(self.size[0]) & !1;
        let height = size[1].min(self.size[1]) & !1;
        Selection::new(
            self.clone(),
            [
                (self.size[0] - width) / 2,
                (self.size[1] - height) / 2,
                width,
                height,
            ],
        )
    }
}

/// A validated selection carries the display snapshot through the countdown. Start
/// refuses a changed display instead of capturing different pixels under the old cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    monitor: Monitor,
    rect: [u32; 4],
}

impl Selection {
    pub fn new(monitor: Monitor, rect: [u32; 4]) -> Result<Self, RegionError> {
        monitor.validate()?;
        frame_crop(rect, monitor.size)?;
        Ok(Self { monitor, rect })
    }

    pub fn monitor(&self) -> &Monitor {
        &self.monitor
    }
    pub fn rect(&self) -> [u32; 4] {
        self.rect
    }
    pub fn desktop_origin(&self) -> [i32; 2] {
        std::array::from_fn(|axis| {
            (i64::from(self.monitor.origin[axis]) + i64::from(self.rect[axis])) as i32
        })
    }

    pub fn revalidate<'a>(&self, monitors: &'a [Monitor]) -> Result<&'a Monitor, RegionError> {
        let mut matching = monitors
            .iter()
            .filter(|monitor| monitor.id == self.monitor.id);
        let current = matching.next().ok_or(RegionError::MissingMonitor)?;
        if matching.next().is_some() {
            return Err(RegionError::MissingMonitor);
        }
        if current != &self.monitor {
            return Err(RegionError::ChangedMonitor);
        }
        current.validate()?;
        frame_crop(self.rect, current.size)?;
        Ok(current)
    }
}

fn finite(point: [f64; 2]) -> Result<(), RegionError> {
    if point.iter().all(|value| value.is_finite()) {
        Ok(())
    } else {
        Err(RegionError::InvalidScale)
    }
}

fn scale_valid(point: [f64; 2], pixels_per_point: f64) -> Result<(), RegionError> {
    finite(point)?;
    if pixels_per_point.is_finite() && pixels_per_point > 0.0 {
        Ok(())
    } else {
        Err(RegionError::InvalidScale)
    }
}

/// Division into logical points followed by multiplication can move an exact
/// integer by a few floating-point ULPs. Correct only that round-trip noise; actual
/// fractional boundaries still use the outward floor/ceil coverage rule.
fn integer_boundary(value: f64) -> f64 {
    let nearest = value.round();
    if (value - nearest).abs() <= value.abs().max(1.0) * f64::EPSILON * 4.0 {
        nearest
    } else {
        value
    }
}

/// Crop edges passed to the native frame buffer: left, top, right, bottom.
pub(crate) fn frame_crop(rect: [u32; 4], size: [u32; 2]) -> Result<[u32; 4], RegionError> {
    let [x, y, width, height] = rect;
    let right = x.checked_add(width).ok_or(RegionError::InvalidRectangle)?;
    let bottom = y.checked_add(height).ok_or(RegionError::InvalidRectangle)?;
    if width < 2
        || height < 2
        || !width.is_multiple_of(2)
        || !height.is_multiple_of(2)
        || right > size[0]
        || bottom > size[1]
    {
        return Err(RegionError::InvalidRectangle);
    }
    Ok([x, y, right, bottom])
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod crop_tests {
    use super::*;

    #[test]
    fn region_crop_never_moves_the_picture_away_from_the_cursor_origin() {
        assert_eq!(
            frame_crop([1260, 700, 20, 20], [1280, 720]).unwrap(),
            [1260, 700, 1280, 720]
        );
        assert!(
            frame_crop([1500, 900, 640, 360], [1280, 720]).is_err(),
            "a stale region must fail instead of moving its picture while cursor coordinates keep the old origin"
        );
    }

    #[test]
    fn region_crop_rejects_display_resize_instead_of_shortening_the_picture() {
        assert!(
            frame_crop([1100, 600, 400, 200], [1280, 720]).is_err(),
            "the displayed selection cannot silently become a different-sized recording"
        );
    }

    #[test]
    fn region_crop_requires_even_nonempty_encoder_dimensions() {
        for rect in [
            [10, 20, 1, 2],
            [10, 20, 0, 2],
            [10, 20, 3, 2],
            [10, 20, 2, 3],
        ] {
            assert!(
                frame_crop(rect, [1280, 720]).is_err(),
                "invalid rectangle {rect:?}"
            );
        }
    }

    #[test]
    fn region_crop_rejects_overflow_without_panicking() {
        assert!(frame_crop([1, 1, u32::MAX, 2], [1280, 720]).is_err());
    }
}
