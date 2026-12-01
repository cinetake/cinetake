use super::*;

fn artwork(size: [u32; 2], policy: &str) -> SvgArtwork {
    parse_svg(
        "Viewport fixture",
        format!(
            r#"<svg width="{}" height="{}" viewBox="10 20 100 100" preserveAspectRatio="{policy}"><rect x="10" y="20" width="100" height="100"/></svg>"#,
            size[0], size[1]
        ).as_bytes(),
    ).unwrap()
}

#[test]
fn all_nine_meet_alignments_keep_the_authored_viewbox_origin() {
    // Literal offsets independently locate a 100-pixel square in either a
    // 200-pixel-wide or a 200-pixel-tall viewport, starting at viewBox (10,20).
    for (align, horizontal, vertical) in [
        ("xMinYMin", -10.0, -20.0),
        ("xMidYMin", 40.0, -20.0),
        ("xMaxYMin", 90.0, -20.0),
        ("xMinYMid", -10.0, 30.0),
        ("xMidYMid", 40.0, 30.0),
        ("xMaxYMid", 90.0, 30.0),
        ("xMinYMax", -10.0, 80.0),
        ("xMidYMax", 40.0, 80.0),
        ("xMaxYMax", 90.0, 80.0),
    ] {
        let wide = artwork([200, 100], &format!("{align} meet"));
        assert_eq!(
            wide.shapes[0].transform,
            [1.0, 0.0, 0.0, 1.0, horizontal, -20.0],
            "{align}"
        );
        let tall = artwork([100, 200], align);
        assert_eq!(
            tall.shapes[0].transform,
            [1.0, 0.0, 0.0, 1.0, -10.0, vertical],
            "{align}"
        );
    }
}

#[test]
fn slice_covers_the_viewport_and_aligns_the_overflow_on_each_axis() {
    for (size, policy, offset) in [
        ([200, 100], "xMinYMin slice", [-20.0, -40.0]),
        ([200, 100], "xMidYMid slice", [-20.0, -90.0]),
        ([200, 100], "xMaxYMax slice", [-20.0, -140.0]),
        ([100, 200], "xMinYMax slice", [-20.0, -40.0]),
        ([100, 200], "xMidYMid slice", [-70.0, -40.0]),
        ([100, 200], "xMaxYMin slice", [-120.0, -40.0]),
    ] {
        let imported = artwork(size, policy);
        assert_eq!(imported.viewport, size);
        assert_eq!(
            imported.shapes[0].transform,
            [2.0, 0.0, 0.0, 2.0, offset[0], offset[1]],
            "{policy}"
        );
        assert_eq!(imported.shapes[0].path[0], SvgCommand::Move([10.0, 20.0]));
        assert_eq!(
            imported.shapes[0].path[2],
            SvgCommand::Line([110.0, 120.0]),
            "the ordinary raster viewport clips without rewriting geometry"
        );
    }
}

#[test]
fn defaults_none_and_local_instances_keep_their_existing_transform_order() {
    let default = parse_svg("Viewport fixture", br#"<svg width="200" height="100" viewBox="10 20 100 100"><rect x="10" y="20" width="100" height="100"/></svg>"#).unwrap();
    assert_eq!(default, artwork([200, 100], "xMidYMid meet"));
    for policy in ["none", "none meet", "none slice"] {
        assert_eq!(
            artwork([200, 100], policy).shapes[0].transform,
            [2.0, 0.0, 0.0, 1.0, -20.0, -20.0]
        );
    }
    let no_view = parse_svg("Viewport fixture", br#"<svg width="200" height="100" preserveAspectRatio="xMaxYMax slice"><rect width="10" height="10"/></svg>"#).unwrap();
    assert_eq!(no_view.shapes[0].transform, IDENTITY);
    let instance = parse_svg("Viewport fixture", br##"<svg width="200" height="100" viewBox="10 20 100 100" preserveAspectRatio="xMaxYMin slice" transform="translate(3 5)"><defs><g id="tile" transform="translate(1 2)"><rect width="10" height="10"/></g></defs><use href="#tile" x="4" y="8"/></svg>"##).unwrap();
    assert_eq!(instance.shapes.len(), 1);
    assert_eq!(
        instance.shapes[0].transform,
        [2.0, 0.0, 0.0, 2.0, -7.0, -15.0]
    );
}

#[test]
fn invalid_policies_numeric_excess_and_nested_viewports_still_refuse() {
    for policy in [
        "",
        "xmidYMid",
        "xMinY",
        "xMinYMin stretch",
        "xMinYMin,meet",
        "defer xMinYMin meet",
        "xMinYMin meet slice",
        "none unknown",
    ] {
        let source = format!(
            r#"<svg width="20" height="10" viewBox="0 0 10 10" preserveAspectRatio="{policy}"><rect width="10" height="10"/></svg>"#
        );
        assert!(
            parse_svg("Invalid policy", source.as_bytes()).is_err(),
            "{policy}"
        );
    }
    for body in [
        r#"<svg width="10" height="10" viewBox="0 0 10 10"><rect width="10" height="10"/></svg>"#,
        r##"<defs><symbol id="tile" viewBox="0 0 10 10"><rect width="10" height="10"/></symbol></defs><use href="#tile"/>"##,
        r##"<defs><rect id="tile" width="10" height="10"/></defs><use href="#tile" width="20" height="10"/>"##,
    ] {
        let source = format!(
            r#"<svg width="20" height="10" viewBox="0 0 10 10" preserveAspectRatio="xMaxYMax slice">{body}</svg>"#
        );
        assert!(parse_svg("Unsupported viewport", source.as_bytes()).is_err());
    }
    assert!(parse_svg("Excess scale", br#"<svg width="20" height="10" viewBox="0 0 0.000000001 10" preserveAspectRatio="xMaxYMin slice"><rect width="1" height="1"/></svg>"#).is_err());
}
