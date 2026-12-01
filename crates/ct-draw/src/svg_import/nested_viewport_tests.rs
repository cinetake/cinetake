use super::*;

fn parse(body: &str) -> Result<SvgArtwork> {
    parse_svg(
        "Nested visible viewport",
        format!(r#"<svg width="100" height="100">{body}</svg>"#).as_bytes(),
    )
}

#[test]
fn nested_viewports_preserve_transform_order_offsets_and_inherited_editable_paints() {
    let artwork = parse_svg("Nested transforms", br#"<svg width="200" height="100" viewBox="0 0 100 100"><g transform="translate(3 4)" fill="red" fill-opacity=".5" opacity=".75"><svg overflow="visible" x="5px" y="6" width="40" height="20px" viewBox="10 20 10 10" transform="scale(2)"><rect x="10" y="20" width="10" height="10"/><svg overflow="visible" x="2" y="3" width="4" height="6" fill="blue"><rect width="1" height="1"/></svg></svg></g></svg>"#).unwrap();
    assert_eq!(artwork.viewport, [200, 100]);
    assert_eq!(artwork.shapes.len(), 2);
    // root meet(+50x) * group(+3,+4) * element scale2 * x/y(+5,+6)
    // * child meet(scale2,-10,-40), then inner native-scale x/y(+2,+3).
    assert_eq!(
        artwork.shapes[0].transform,
        [4.0, 0.0, 0.0, 4.0, 43.0, -64.0]
    );
    assert_eq!(
        artwork.shapes[1].transform,
        [4.0, 0.0, 0.0, 4.0, 51.0, -52.0]
    );
    assert_eq!(artwork.shapes[0].path[0], SvgCommand::Move([10.0, 20.0]));
    assert_eq!(
        artwork.shapes[0].fill.unwrap().paint.original,
        [255, 0, 0, 255]
    );
    assert_eq!(
        artwork.shapes[1].fill.unwrap().paint.original,
        [0, 0, 255, 255]
    );
    assert_eq!(artwork.shapes[0].fill.unwrap().paint.opacity, 0.5);
    assert_eq!(artwork.shapes[1].fill.unwrap().paint.opacity, 0.5);
    assert_eq!(
        artwork.opacity_groups,
        [SvgOpacityGroup {
            first_shape: 0,
            end_shape: 2,
            opacity: 0.75
        }]
    );
    let mut edited = artwork.clone();
    edited.shapes[0].fill.as_mut().unwrap().paint.override_color = Some([1, 2, 3, 255]);
    assert_eq!(edited.shapes[0].transform, artwork.shapes[0].transform);
    assert_eq!(edited.shapes[1], artwork.shapes[1]);
}

#[test]
fn nested_viewport_aspect_policies_and_native_scale_have_literal_matrices() {
    for (policy, width, height, expected) in [
        ("xMaxYMin meet", "30", "10", [1.0, 0.0, 0.0, 1.0, 24.0, 5.0]),
        (
            "xMinYMax slice",
            "30",
            "10",
            [3.0, 0.0, 0.0, 3.0, 4.0, -15.0],
        ),
        ("none slice", "30", "10", [3.0, 0.0, 0.0, 1.0, 4.0, 5.0]),
        ("none", "2.5px", "1.25", [0.25, 0.0, 0.0, 0.125, 4.0, 5.0]),
    ] {
        let artwork = parse(&format!(r#"<svg overflow="visible" x="4" y="5" width="{width}" height="{height}" viewBox="0 0 10 10" preserveAspectRatio="{policy}"><rect width="10" height="10"/></svg>"#)).unwrap();
        assert_eq!(
            artwork.shapes[0].transform, expected,
            "{policy}, {width}x{height}"
        );
    }
    let native = parse(r#"<svg overflow="visible" x="4" y="5" width="30" height="10" preserveAspectRatio="xMaxYMax slice"><rect x="-2" width="40" height="20"/></svg>"#).unwrap();
    assert_eq!(native.shapes[0].transform, [1.0, 0.0, 0.0, 1.0, 4.0, 5.0]);
}

#[test]
fn nested_viewports_keep_definition_reference_opacity_and_work_limits() {
    let artwork = parse(r##"<defs><g id="tile"><svg overflow="visible" x="2" y="3" width="4" height="4" viewBox="0 0 2 2"><rect width="2" height="2"/></svg></g></defs><use href="#tile" x="10" fill="red"/><use href="#tile" x="30" fill="blue"/>"##).unwrap();
    assert_eq!(artwork.shapes.len(), 2);
    assert_eq!(artwork.shapes[0].transform, [2.0, 0.0, 0.0, 2.0, 12.0, 3.0]);
    assert_eq!(artwork.shapes[1].transform, [2.0, 0.0, 0.0, 2.0, 32.0, 3.0]);
    let opacity = parse(r#"<svg overflow="visible" width="10" height="10" opacity=".5"><rect width="10" height="10"/><rect width="5" height="5"/></svg>"#).unwrap();
    assert_eq!(
        opacity.opacity_groups,
        [SvgOpacityGroup {
            first_shape: 0,
            end_shape: 2,
            opacity: 0.5
        }]
    );
    assert!(parse(r#"<g opacity=".5"><svg overflow="visible" width="10" height="10" opacity=".5"><rect width="1" height="1"/></svg></g>"#).unwrap_err().contains("Nested nonopaque"));
    assert!(parse(r##"<svg id="viewport" overflow="visible" width="4" height="4"><rect width="4" height="4"/></svg><use href="#viewport"/>"##).unwrap_err().contains("SVG use targets"));
    let shape = r#"<rect width="1" height="1"/>"#;
    let nested = |count| {
        format!(
            r#"<svg overflow="visible" width="1" height="1">{}</svg>"#,
            shape.repeat(count)
        )
    };
    assert_eq!(parse(&nested(512)).unwrap().shapes.len(), 512);
    assert!(
        parse(&nested(513))
            .unwrap_err()
            .contains("512 painted shapes")
    );
}

#[test]
fn nested_viewports_refuse_implicit_clipping_units_styles_and_unsafe_numbers_even_unused() {
    for attributes in [
        r#"width="10" height="10""#,
        r#"overflow="hidden" width="10" height="10""#,
        r#"overflow="auto" width="10" height="10""#,
        r#"overflow="visible" width="10""#,
        r#"overflow="visible" width="auto" height="10""#,
        r#"overflow="visible" width="10%" height="10""#,
        r#"overflow="visible" width="1cm" height="10""#,
        r#"overflow="visible" width="0" height="10""#,
        r#"overflow="visible" width="8193" height="10""#,
        r#"overflow="visible" width="10" height="-1""#,
        r#"overflow="visible" width="10" height="10" x="10%""#,
        r#"overflow="visible" width="10" height="10" x="1e300""#,
        r#"overflow="visible" width="10" height="10" viewBox="0 0 0 1""#,
        r#"overflow="visible" width="10" height="10" viewBox="0 0 1 1" preserveAspectRatio="defer none""#,
        r#"overflow="visible" width="10" height="10" style="overflow:visible""#,
        r#"overflow="visible" width="10" height="10" style="width:10px""#,
        r#"overflow="visible" width="10" height="10" onload="alert(1)""#,
    ] {
        assert!(parse(&format!(r#"<defs><svg {attributes}><rect width="1" height="1"/></svg></defs><rect width="1" height="1"/>"#)).is_err(), "{attributes}");
    }
    assert!(parse(r#"<svg overflow="visible" width="8192" height="1" viewBox="0 0 .000000001 1" preserveAspectRatio="none"><rect width="1" height="1"/></svg>"#).is_err());
    assert!(parse(r#"<svg overflow="visible" width="1e-320" height="1" viewBox="0 0 1000000 1" preserveAspectRatio="none"><rect width="1" height="1"/></svg>"#).is_err());
    // Existing root and symbol policies are not broadened by nested admission.
    assert!(
        parse_svg(
            "root",
            br#"<svg overflow="visible" width="10" height="10"><rect width="1" height="1"/></svg>"#
        )
        .is_err()
    );
    assert!(parse(r##"<symbol id="s" width="10" height="10"><svg overflow="visible" width="1" height="1"><rect width="1" height="1"/></svg></symbol><use href="#s"/>"##).is_err());
}
