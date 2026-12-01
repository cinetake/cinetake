//! Preserves physical integer edges after egui's f32 pointer conversion. The capture
//! geometry still accepts true f64 fractional coordinates without this UI tolerance.
use ct_capture::region::{Monitor, RegionError, Selection};

pub(super) fn drag(
    monitor: &Monitor,
    start: [f32; 2],
    end: [f32; 2],
    scale: f32,
) -> Result<Selection, RegionError> {
    if !scale.is_finite() || scale <= 0.0 {
        return Err(RegionError::InvalidScale);
    }
    // Physical units avoid a second division/multiplication round trip in geometry.
    monitor.drag(
        start.map(|value| pixel(value, scale)),
        end.map(|value| pixel(value, scale)),
        1.0,
        6.0 * f64::from(scale),
    )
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
