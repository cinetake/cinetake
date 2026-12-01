//! Linear transforms bake the scalar field into the existing persisted axis.
use super::*;

fn fixture(transform: Option<&str>, spread: &str, shape_transform: &str) -> String {
    let transform = transform.map_or_else(String::new, |value| {
        format!(r#" gradientTransform="{value}""#)
    });
    format!(
        r##"<svg width="80" height="64"><defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="32" y2="0" spreadMethod="{spread}"{transform}><stop offset="0" stop-color="black"/><stop offset="1" stop-color="white"/></linearGradient></defs><rect width="80" height="64" transform="{shape_transform}" fill="url(#g)"/></svg>"##
    )
}

#[test]
fn linear_gradient_transform_preserves_identity_bakes_covectors_and_refuses_invalid_even_unused() {
    let original = parse_svg("Identity", fixture(None, "pad", "").as_bytes()).unwrap();
    for identity in ["matrix(1 0 0 1 0 0)", "translate(2 -3) translate(-2 3)"] {
        let identity =
            parse_svg("Identity", fixture(Some(identity), "pad", "").as_bytes()).unwrap();
        assert_eq!(identity, original);
        assert_eq!(
            serde_json::to_vec(&identity).unwrap(),
            serde_json::to_vec(&original).unwrap()
        );
    }
    for (transform, start, end) in [
        ("scale(2)", [0.0, 0.0], [64.0, 0.0]),
        ("translate(8 12) scale(2 3)", [8.0, 12.0], [72.0, 12.0]),
        ("scale(2 3) translate(8 12)", [16.0, 36.0], [80.0, 36.0]),
        ("matrix(-2 0 0 1 64 0)", [64.0, 0.0], [0.0, 0.0]),
        ("matrix(2 .5 1 1 8 12)", [8.0, 12.0], [32.0, -12.0]),
    ] {
        let artwork =
            parse_svg("Baked axis", fixture(Some(transform), "pad", "").as_bytes()).unwrap();
        let linear = artwork.gradients[0].as_linear().unwrap();
        for (actual, expected) in linear
            .start
            .into_iter()
            .chain(linear.end)
            .zip(start.into_iter().chain(end))
        {
            assert!(
                (actual - expected).abs() <= 1.0e-12,
                "{transform}: {linear:?}"
            );
        }
        assert!(!serde_json::to_string(linear).unwrap().contains("transform"));
    }
    let diagonal = fixture(Some("scale(2 1)"), "pad", "").replace(r#"y2="0""#, r#"y2="16""#);
    let diagonal = parse_svg("Nonuniform diagonal", diagonal.as_bytes()).unwrap();
    let diagonal = diagonal.gradients[0].as_linear().unwrap();
    for value in diagonal.end {
        assert!((value - 40.0).abs() <= 1.0e-12);
    }

    // Exact former wrapped negative; the old source is retained in the handoff.
    let scale_two = GRADIENT.replace(r#"x2="16px""#, r#"x2="16" gradientTransform="scale(2)""#);
    let unused = source(&scale_two, r#"<rect width="8" height="8"/>"#);
    assert!(
        parse_svg("Unused invalid gradient", unused.as_bytes())
            .unwrap()
            .gradients
            .is_empty()
    );
    let used = source(
        &scale_two,
        r##"<rect width="8" height="8" fill="url(#g)"/>"##,
    );
    let used = parse_svg("Former transform", used.as_bytes()).unwrap();
    let linear = used.gradients[0].as_linear().unwrap();
    assert_eq!(linear.start, [0.0, 0.0]);
    assert_eq!(linear.end, [32.0, 0.0]);

    for transform in [
        "scale(0)",
        "matrix(1 1 1 1 0 0)",
        "matrix(1 1 1 1.0000000000000002 0 0)",
        "scale(1000001)",
        "matrix(NaN 0 0 1 0 0)",
        "translate(1px)",
    ] {
        let definition = GRADIENT.replace(
            r#"id="g""#,
            &format!(r#"id="g" gradientTransform="{transform}""#),
        );
        for body in [
            r#"<rect width="8" height="8"/>"#,
            r##"<rect width="8" height="8" fill="url(#g)"/>"##,
        ] {
            assert!(
                parse_svg("Invalid transform", source(&definition, body).as_bytes()).is_err(),
                "{transform}"
            );
        }
    }
    let excessive = "translate(0) ".repeat(129);
    assert!(
        parse_svg(
            "Transform budget",
            fixture(Some(&excessive), "pad", "").as_bytes()
        )
        .is_err()
    );
}

#[test]
fn linear_gradient_transform_raster_matches_independent_sheared_scalar_and_shape_order() {
    for mode in ["pad", "repeat", "reflect"] {
        for (shape_transform, shift) in [("", 4.0), ("translate(4 6)", 6.0)] {
            let source = fixture(Some("matrix(2 .5 1 1 8 12)"), mode, shape_transform);
            let artwork = parse_svg("Transformed scalar", source.as_bytes()).unwrap();
            let raster = crate::svg::rasterize(&artwork, [80, 64]).unwrap();
            let mut legacy = parse_svg(
                "Literal legacy axis",
                fixture(None, mode, shape_transform).as_bytes(),
            )
            .unwrap();
            let mut axis = legacy.gradients[0].as_linear().unwrap().clone();
            axis.start = [8.0, 12.0];
            axis.end = [32.0, -12.0];
            legacy.gradients[0] = axis.into();
            let legacy = crate::svg::rasterize(&legacy, [80, 64]).unwrap();
            for y in 0..64 {
                for x in 0..80 {
                    assert_eq!(
                        raster.pixel(x, y),
                        legacy.pixel(x, y),
                        "literal legacy axis {mode}/{shape_transform} ({x},{y})"
                    );
                }
            }
            // Independent q=[1/48,-1/48], start=[8,12]. The shape translation
            // applies outside the gradient: t=(pixel_x-pixel_y+shift)/48.
            // The exact repeat seam at (6,12)/shift6 is already retained in
            // the all-pixel literal-legacy comparison above. Its mathematical
            // t=0 does not define which side native f32 roundoff samples; use
            // its continuous neighbour for this independent one-level oracle.
            assert_eq!((6.0_f64 - 12.0 + 6.0) / 48.0, 0.0);
            for (x, y) in [(7, 12), (12, 12), (24, 12), (48, 12), (72, 12), (24, 48)] {
                let t = (f64::from(x) - f64::from(y) + shift) / 48.0;
                let u = match mode {
                    "repeat" => t.rem_euclid(1.0),
                    "reflect" => 1.0 - (t.rem_euclid(2.0) - 1.0).abs(),
                    _ => t.clamp(0.0, 1.0),
                };
                let expected = (255.0 * u).round() as u8;
                let pixel = raster.pixel(x, y);
                assert!(
                    pixel[..3].iter().all(|value| value.abs_diff(expected) <= 1),
                    "{mode}/{shape_transform} ({x},{y}): {pixel:?} vs {expected}"
                );
                assert_eq!(pixel[3], 255);
            }
        }
    }
}
