//! Physical geometry preconditions for the two generated windows only.

#[derive(Clone, Copy, Debug)]
pub struct Geometry {
    pub bounds: [i32; 4],
    pub visible: bool,
    pub minimized: bool,
    pub cloaked: bool,
    pub topmost: bool,
}

/// A visible opaque topmost cover is above the non-topmost target. HWND identity,
/// ownership, opacity, and no-activation styles are validated by the native owner.
pub fn validate(target: Geometry, cover: Geometry) -> Result<(), String> {
    let [left, top, right, bottom] = target.bounds;
    if i64::from(right) - i64::from(left) != 320
        || i64::from(bottom) - i64::from(top) != 240
        || target.bounds != cover.bounds
        || !target.visible
        || !cover.visible
        || target.minimized
        || cover.minimized
        || target.cloaked
        || cover.cloaked
        || target.topmost
        || !cover.topmost
    {
        return Err("owned cover no longer fully overlaps the visible non-topmost target".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair() -> (Geometry, Geometry) {
        let target = Geometry {
            bounds: [64, 64, 384, 304],
            visible: true,
            minimized: false,
            cloaked: false,
            topmost: false,
        };
        (
            target,
            Geometry {
                topmost: true,
                ..target
            },
        )
    }

    #[test]
    fn exact_physical_coverage_accepts_signed_origins() {
        let (mut target, mut cover) = pair();
        assert!(validate(target, cover).is_ok());
        target.bounds = [-960, -240, -640, 0];
        cover.bounds = target.bounds;
        assert!(validate(target, cover).is_ok());
    }

    #[test]
    fn one_pixel_displacement_smaller_or_overflowing_rectangles_cannot_pass() {
        let (target, cover) = pair();
        for bounds in [
            [65, 64, 385, 304],
            [64, 65, 384, 305],
            [64, 64, 383, 304],
            [64, 64, 384, 303],
        ] {
            assert!(validate(target, Geometry { bounds, ..cover }).is_err());
        }
        let bounds = [i32::MIN, i32::MIN, i32::MAX, i32::MAX];
        assert!(validate(Geometry { bounds, ..target }, Geometry { bounds, ..cover }).is_err());
    }

    #[test]
    fn hidden_or_minimized_windows_and_missing_relative_z_order_cannot_pass() {
        let (target, cover) = pair();
        for invalid in [
            Geometry {
                visible: false,
                ..target
            },
            Geometry {
                minimized: true,
                ..target
            },
            Geometry {
                topmost: true,
                ..target
            },
        ] {
            assert!(validate(invalid, cover).is_err());
        }
        for invalid in [
            Geometry {
                visible: false,
                ..cover
            },
            Geometry {
                minimized: true,
                ..cover
            },
            Geometry {
                topmost: false,
                ..cover
            },
        ] {
            assert!(validate(target, invalid).is_err());
        }
    }

    #[test]
    fn visible_style_does_not_license_a_dwm_cloaked_target_or_cover() {
        let (target, cover) = pair();
        assert!(validate(target, cover).is_ok());
        assert!(
            validate(
                Geometry {
                    cloaked: true,
                    ..target
                },
                cover
            )
            .is_err()
        );
        assert!(
            validate(
                target,
                Geometry {
                    cloaked: true,
                    ..cover
                }
            )
            .is_err()
        );
    }
}
