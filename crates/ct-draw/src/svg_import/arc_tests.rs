use super::*;

fn artwork(path: &str) -> SvgArtwork {
    parse_svg(
        "Arc fixture",
        format!(r#"<svg width="100" height="100"><path d="{path}"/></svg>"#).as_bytes(),
    )
    .unwrap()
}

fn near(actual: [f64; 2], expected: [f64; 2]) {
    for (a, b) in actual.into_iter().zip(expected) {
        assert!((a - b).abs() < 1e-9, "{actual:?} != {expected:?}");
    }
}

#[test]
fn absolute_relative_and_negative_radius_arcs_keep_geometry_and_paints() {
    // This formerly unsupported path is now accepted through the arc importer.
    artwork("M0 0 A1 1 0 0 0 2 2");
    let absolute = artwork("M10 0 A10 10 0 0 1 0 10");
    let relative = artwork("M10 0 a-10 -10 0 0 1 -10 10");
    assert_eq!(absolute, relative);
    assert_eq!(absolute.shapes[0].path.len(), 2);
    let SvgCommand::Cubic(first, second, end) = absolute.shapes[0].path[1] else {
        panic!("quarter circle must remain curved");
    };
    near(first, [10.0, 10.0 * KAPPA]);
    near(second, [10.0 * KAPPA, 10.0]);
    assert_eq!(end, [0.0, 10.0], "authored endpoint is exact");
    let transformed = parse_svg(
        "Transformed arc",
        br##"<svg width="200" height="100" viewBox="0 0 100 100"><g transform="translate(10 20)" color="#123456"><path d="M10 0 a10 10 0 0 1 -10 10" fill="none" stroke="currentColor" stroke-opacity="0.5" stroke-width="2"/></g></svg>"##,
    )
    .unwrap();
    let shape = &transformed.shapes[0];
    assert_eq!(shape.path, absolute.shapes[0].path);
    assert_eq!(shape.transform, [1.0, 0.0, 0.0, 1.0, 60.0, 20.0]);
    assert!(shape.fill.is_none());
    let stroke = shape.stroke.unwrap();
    assert_eq!(stroke.paint.original, [0x12, 0x34, 0x56, 255]);
    assert_eq!(stroke.paint.opacity, 0.5);
    assert_eq!(stroke.width, 2.0);
}

#[test]
fn flags_rotation_and_radius_correction_preserve_distinct_arcs() {
    let enlarged = artwork("M0 0 A1 1 0 0 1 20 0");
    assert_eq!(enlarged.shapes[0].path.len(), 3);
    let SvgCommand::Cubic(_, _, middle) = enlarged.shapes[0].path[1] else {
        panic!("enlarged radius must describe a semicircle");
    };
    near(middle, [10.0, -10.0]);
    let tiny = artwork("M0 0 A1e-300 1e-300 0 0 1 20 0");
    assert_eq!(
        tiny, enlarged,
        "small nonzero radii enlarge instead of becoming a line"
    );
    let small = artwork("M10 0 A10 10 0 0 1 0 10");
    let large = artwork("M10 0 A10 10 0 1 1 0 10");
    let reverse = artwork("M10 0 A10 10 0 0 0 0 10");
    assert_eq!(large.shapes[0].path.len(), 4);
    assert_ne!(small.shapes[0].path, reverse.shapes[0].path);
    let almost_closed = artwork("M0 0 A10 10 0 1 1 1e-30 0");
    assert_eq!(almost_closed.shapes[0].path.len(), 5);
    assert!(matches!(
        almost_closed.shapes[0].path.last(),
        Some(SvgCommand::Cubic(_, _, [x, y])) if *x == 1e-30 && *y == 0.0
    ));
    let rotated = artwork("M0 20 A20 10 90 0 1 -10 0");
    let SvgCommand::Cubic(first, second, end) = rotated.shapes[0].path[1] else {
        panic!("rotated ellipse must be curved");
    };
    near(first, [-10.0 * KAPPA, 20.0]);
    near(second, [-10.0, 20.0 * KAPPA]);
    assert_eq!(end, [-10.0, 0.0]);
}

#[test]
fn degenerate_arcs_do_not_paint_dots_or_change_smooth_and_close_semantics() {
    assert_eq!(
        artwork("M5 7 A10 20 45 1 1 5 7").shapes[0].path,
        vec![SvgCommand::Move([5.0, 7.0])],
        "coincident endpoints omit the arc, including a round-cap zero-length line"
    );
    for radii in ["0 20", "10 0", "0 0"] {
        assert_eq!(
            artwork(&format!("M0 0 A{radii} 45 1 1 5 7")).shapes[0].path,
            vec![SvgCommand::Move([0.0, 0.0]), SvgCommand::Line([5.0, 7.0])]
        );
    }
    let smooth = artwork("M0 0 C0 5 5 5 5 0 A10 10 0 0 1 5 0 S10 5 10 0");
    assert_eq!(
        smooth.shapes[0].path[2],
        SvgCommand::Cubic([5.0, 0.0], [10.0, 5.0], [10.0, 0.0]),
        "omitting an arc must not revive a previous reflected control point"
    );
    let smooth_quad = artwork("M0 0 Q0 5 5 0 A10 10 0 0 1 5 0 t5 0");
    assert_eq!(
        smooth_quad.shapes[0].path[2],
        SvgCommand::Quad([5.0, 0.0], [10.0, 0.0])
    );
    let after_curve = artwork("M10 0 A10 10 0 0 1 0 10 s5 5 10 0");
    assert_eq!(
        after_curve.shapes[0].path[2],
        SvgCommand::Cubic([0.0, 10.0], [5.0, 15.0], [10.0, 10.0]),
        "arc-generated cubics do not supply SVG S reflection"
    );
    let closed = artwork("M10 10 l10 0 a10 10 0 0 1 -10 10 z l5 0");
    assert_eq!(
        closed.shapes[0].path.last(),
        Some(&SvgCommand::Line([15.0, 10.0]))
    );
    assert!(closed.shapes[0].path.contains(&SvgCommand::Close));
}

#[test]
fn invalid_and_expanding_arcs_keep_existing_resource_bounds() {
    for path in [
        "M0 0 A10 10 0 2 1 20 0",
        "M0 0 A10 10 0 0 2 20 0",
        "M0 0 A10 10 0 0 1 20",
        "M0 0 A1e300 10 0 0 1 20 0",
        "M0 0 A1e-6 1000000 0 0 1 20 20",
        "M1000000 0 a10 10 0 0 1 20 0",
    ] {
        assert!(
            parse_svg(
                "Refused arc",
                format!(r#"<svg width="100" height="100"><path d="{path}"/></svg>"#).as_bytes()
            )
            .is_err(),
            "{path}"
        );
    }
    // Only 5001 raw commands, but 10001 commands after semicircle expansion.
    let path = format!(
        "M0 0 {}",
        "a10 10 0 0 1 20 0 a10 10 0 0 1 -20 0 ".repeat(2500)
    );
    let error = parse_svg(
        "Expanded arc limit",
        format!(r#"<svg width="100" height="100"><path d="{path}"/></svg>"#).as_bytes(),
    )
    .unwrap_err();
    assert!(error.contains("arc expansion"), "{error}");
}
