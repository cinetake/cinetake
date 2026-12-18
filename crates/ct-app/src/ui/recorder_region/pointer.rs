//! Preserves physical integer edges after egui's f32 pointer conversion. The capture
//! geometry still accepts true f64 fractional coordinates without this UI tolerance.
use ct_capture::region::{Monitor, RegionError, Selection};
use egui::CursorIcon;

const SNAP: f64 = 6.0;
const REACH: f64 = 8.0;

#[derive(Clone, Copy, PartialEq)]
enum Edge {
    Min,
    Max,
}

#[derive(Clone, Copy)]
enum Action {
    Draw(Option<[u32; 4]>),
    Move([u32; 4]),
    Resize([u32; 4], [Option<Edge>; 2]),
}

/// Keep the initial grab and rectangle fixed through the whole gesture.
#[derive(Clone, Copy)]
pub(super) struct Drag {
    start: [f64; 2],
    action: Action,
}

impl Drag {
    pub(super) fn at(selection: Option<&Selection>, point: [f32; 2], scale: f32) -> Self {
        let start = point.map(|value| pixel(value, scale));
        let action = selection.map_or(Action::Draw(None), |selection| {
            let rect = selection.rect();
            let reach = REACH * f64::from(scale);
            let mut edges = [None; 2];
            for axis in 0..2 {
                let from_min = start[axis] - f64::from(rect[axis]);
                let from_max = f64::from(rect[axis + 2]) - from_min;
                if from_min < -reach || from_max < -reach {
                    return Action::Draw(Some(rect));
                }
                if from_min.min(from_max) <= reach {
                    edges[axis] = Some(if from_min <= from_max {
                        Edge::Min
                    } else {
                        Edge::Max
                    });
                }
            }
            if edges != [None; 2] {
                Action::Resize(rect, edges)
            } else if rect[2..] == selection.monitor().size.map(|size| size & !1) {
                // A full-display preset leaves no space outside to start a new region.
                Action::Draw(Some(rect))
            } else {
                Action::Move(rect)
            }
        });
        Self { start, action }
    }

    pub(super) fn cursor(self) -> CursorIcon {
        match self.action {
            Action::Draw(_) => CursorIcon::Crosshair,
            Action::Move(_) => CursorIcon::Move,
            Action::Resize(_, [Some(x), Some(y)]) if x == y => CursorIcon::ResizeNwSe,
            Action::Resize(_, [Some(_), Some(_)]) => CursorIcon::ResizeNeSw,
            Action::Resize(_, [Some(_), None]) => CursorIcon::ResizeHorizontal,
            Action::Resize(_, [None, _]) => CursorIcon::ResizeVertical,
        }
    }

    pub(super) fn update(
        self,
        monitor: &Monitor,
        end: [f32; 2],
        scale: f32,
    ) -> Result<Selection, RegionError> {
        if !scale.is_finite() || scale <= 0.0 {
            return Err(RegionError::InvalidScale);
        }
        let end = end.map(|value| pixel(value, scale));
        let snap = SNAP * f64::from(scale);
        let mut rect = match self.action {
            // Sense::drag starts on press. A click outside must not erase the region.
            Action::Draw(Some(rect)) if self.start == end => {
                return Selection::new(monitor.clone(), rect);
            }
            Action::Draw(_) => return monitor.drag(self.start, end, 1.0, snap),
            Action::Move(rect) | Action::Resize(rect, _) => rect,
        };
        for axis in 0..2 {
            let delta = (end[axis] - self.start[axis]).round();
            if delta == 0.0 {
                continue;
            }
            let min = rect[axis];
            let size = rect[axis + 2];
            let max = min + size;
            let limit = monitor.size[axis];
            if let Action::Resize(_, edges) = self.action {
                // Round the extent, never the fixed opposite edge.
                let (extent, room) = match edges[axis] {
                    None => continue,
                    Some(Edge::Min) => (f64::from(size) - delta, max),
                    Some(Edge::Max) => (f64::from(size) + delta, limit - min),
                };
                let extent = if extent >= f64::from(room) - snap && extent > f64::from(size) {
                    room
                } else {
                    (extent as u32).max(2)
                } & !1;
                rect[axis + 2] = extent;
                if edges[axis] == Some(Edge::Min) {
                    rect[axis] = max - extent;
                }
            } else {
                let origin = f64::from(min) + delta;
                let last = limit - size;
                rect[axis] = if delta < 0.0 && origin <= snap {
                    0
                } else if delta > 0.0 && origin >= f64::from(last) - snap {
                    last
                } else {
                    origin as u32
                };
            }
        }
        Selection::new(monitor.clone(), rect)
    }
}

fn pixel(value: f32, scale: f32) -> f64 {
    let physical = f64::from(value) * f64::from(scale);
    if !physical.is_finite() {
        return physical;
    }
    let half_ulp = |value: f32| {
        ((f64::from(value.next_up()) - f64::from(value))
            .max(f64::from(value) - f64::from(value.next_down())))
            / 2.0
    };
    let coordinate_error = half_ulp(value);
    let scale_error = half_ulp(scale);
    let uncertainty = (coordinate_error * f64::from(scale).abs()
        + scale_error * f64::from(value).abs()
        + coordinate_error * scale_error)
        .min(0.25);
    let integer = physical.round();
    if (physical - integer).abs() <= uncertainty {
        integer
    } else {
        physical
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::recorder_region::tests::monitor;

    #[test]
    fn all_edges_and_corners_hold_the_opposite_side_at_fractional_dpi() {
        let selection = Selection::new(monitor(), [101, 201, 400, 300]).unwrap();
        let scale = 1.875;
        let point = |x, y| [x / scale, y / scale];
        for (x, y, expected) in [
            (101., 201., [121, 171, 380, 330]),
            (301., 201., [101, 171, 400, 330]),
            (501., 201., [101, 171, 420, 330]),
            (501., 351., [101, 201, 420, 300]),
            (501., 501., [101, 201, 420, 270]),
            (301., 501., [101, 201, 400, 270]),
            (101., 501., [121, 201, 380, 270]),
            (101., 351., [121, 201, 380, 300]),
        ] {
            // Press slightly off the handle. Only the pointer delta should count.
            let drag = Drag::at(Some(&selection), point(x + 3., y - 2.), scale);
            let end = point(x + 23., y - 32.);
            assert_eq!(
                drag.update(&monitor(), end, scale).unwrap().rect(),
                expected
            );
        }
    }

    #[test]
    fn resize_stays_valid_at_the_display_and_when_crossing_the_anchor() {
        let selection = Selection::new(monitor(), [101, 201, 400, 300]).unwrap();
        let drag = Drag::at(Some(&selection), [101., 201.], 1.);
        let resize = |end| drag.update(&monitor(), end, 1.).unwrap().rect();
        assert_eq!(resize([600., 700.]), [499, 499, 2, 2]);
        assert_eq!(resize([-10., 4.]), [1, 1, 500, 500]);
        assert_eq!(resize([101., 201.]), selection.rect());
        assert_eq!(resize([120., 222.]), [121, 223, 380, 278]);
    }

    #[test]
    fn move_preserves_size_and_full_screen_still_allows_a_new_drag() {
        let selected = Selection::new(monitor(), [101, 201, 400, 300]).unwrap();
        let outside = Drag::at(Some(&selected), [60., 170.], 1.);
        assert_eq!(
            outside.update(&monitor(), [60., 170.], 1.).unwrap(),
            selected
        );
        let drag = Drag::at(Some(&selected), [300., 300.], 1.);
        assert_eq!(drag.cursor(), CursorIcon::Move);
        assert_eq!(
            drag.update(&monitor(), [0., 897.], 1.).unwrap().rect(),
            [0, 600, 400, 300]
        );
        let full = monitor().preset(monitor().size).unwrap();
        assert_eq!(
            Drag::at(Some(&full), [300., 300.], 1.).cursor(),
            CursorIcon::Crosshair
        );
        assert_eq!(
            Drag::at(Some(&full), [1599., 899.], 1.).cursor(),
            CursorIcon::ResizeNwSe
        );
    }

    #[test]
    fn integer_mouse_edges_survive_the_f32_round_trip_at_fractional_dpi() {
        for scale in [1.0_f32, 1.25, 1.5, 1.875, 2.0, 2.25] {
            for physical in [1, 29, 97, 123, 817, 1403, 3840, 16384] {
                assert_eq!(
                    pixel(physical as f32 / scale, scale),
                    f64::from(physical),
                    "{physical} at {scale}"
                );
            }
        }
    }

    #[test]
    fn representable_subpixel_edges_are_not_rounded_to_whole_pixels() {
        for value in [12.125_f32, 29.25, 97.5, 1403.75] {
            assert_eq!(pixel(value, 1.0), f64::from(value));
        }
        assert_eq!(pixel(10.25, 1.5), 15.375);
    }
}
