use super::*;

fn parse(body: &str) -> Result<SvgArtwork> {
    parse_svg(
        "Opacity",
        format!(r#"<svg width="32" height="16">{body}</svg>"#).as_bytes(),
    )
}

#[test]
fn opacity_contract_expansion_preserves_the_two_original_wrapped_inputs() {
    // These exact inputs were negative fixtures before static object opacity.
    // The archived originals and replacement nested refusals predate any run.
    let visible = parse_svg(
        "fixture",
        br#"<svg width="10" height="10"><g opacity="0.5"><rect width="2" height="2"/></g></svg>"#,
    )
    .unwrap();
    assert_eq!(
        visible.opacity_groups,
        vec![SvgOpacityGroup {
            first_shape: 0,
            end_shape: 1,
            opacity: 0.5
        }]
    );
    let unused = parse_svg("fixture", br#"<svg width="100" height="100"><defs><g opacity="0.5"/></defs><rect width="1" height="1"/></svg>"#).unwrap();
    assert_eq!(unused.shapes.len(), 1);
    assert!(unused.opacity_groups.is_empty());
}

#[test]
fn object_opacity_is_noninherited_inline_normalized_and_local_instance_scoped() {
    let artwork = parse(r##"<defs><symbol id="s" width="8" height="8" viewBox="0 0 8 8" overflow="visible"><rect width="8" height="8"/></symbol></defs><g opacity=".5"><rect width="8" height="8"/><rect x="8" width="8" height="8" opacity="1"/></g><use href="#s" x="16" opacity=".25"/><rect x="24" width="8" height="8" opacity=".1" style="opacity:2"/>"##).unwrap();
    assert_eq!(artwork.shapes.len(), 4);
    let symbol = parse(r##"<defs><symbol id="s" width="8" height="8" overflow="visible" opacity=".5"><rect width="8" height="8"/></symbol></defs><use href="#s"/>"##).unwrap();
    assert_eq!(
        symbol.opacity_groups,
        vec![SvgOpacityGroup {
            first_shape: 0,
            end_shape: 1,
            opacity: 0.5
        }]
    );
    assert_eq!(
        artwork.opacity_groups,
        vec![
            SvgOpacityGroup {
                first_shape: 0,
                end_shape: 2,
                opacity: 0.5
            },
            SvgOpacityGroup {
                first_shape: 2,
                end_shape: 3,
                opacity: 0.25
            },
        ]
    );
    assert_eq!(
        parse(r#"<rect width="8" height="8" opacity="-2"/>"#)
            .unwrap()
            .opacity_groups[0]
            .opacity,
        0.0
    );
    assert!(
        parse(r#"<rect width="8" height="8" style="opacity:.5" opacity="1"/>"#)
            .unwrap()
            .uses_opacity_groups()
    );
    assert!(parse(r#"<svg/>"#).is_err());
    assert!(
        parse(r#"<g opacity="1"><rect width="8" height="8" opacity="inherit"/></g>"#)
            .unwrap()
            .opacity_groups
            .is_empty()
    );
    for body in [
        r#"<g opacity="0"><rect width="8" height="8" opacity=".5"/></g>"#,
        r#"<g opacity=".5"><rect width="8" height="8" opacity="inherit"/></g>"#,
        r#"<defs><g opacity=".5"><g opacity=".5"/></g></defs>"#,
        r##"<defs><g id="t" opacity=".5"/><g opacity=".5"><use href="#t"/></g></defs>"##,
        r##"<defs><g id="t" opacity="inherit"><rect width="8" height="8"/></g></defs><use href="#t" opacity=".5"/>"##,
        r#"<rect width="8" height="8" opacity="50%%"/>"#,
        r#"<rect width="8" height="8" opacity="NaN"/>"#,
    ] {
        assert!(parse(body).is_err(), "{body}");
    }
    let root = parse_svg("root", br#"<svg width="32" height="16" opacity=".5"><rect width="8" height="8"/><rect x="8" width="8" height="8"/></svg>"#).unwrap();
    assert_eq!(
        root.opacity_groups,
        vec![SvgOpacityGroup {
            first_shape: 0,
            end_shape: 2,
            opacity: 0.5
        }]
    );
    // An unused opacity scope must validate local references without expanding
    // every path of a convergent DAG. No geometry/path work is charged twice.
    let mut dag = String::from(r#"<defs><g id="n0"><rect width="1" height="1"/></g>"#);
    for n in 1..=12 {
        dag.push_str(&format!(
            r##"<g id="n{n}"><use href="#n{}"/><use href="#n{}"/></g>"##,
            n - 1,
            n - 1
        ));
    }
    dag.push_str(r##"<g opacity=".5"><use href="#n12"/></g></defs><rect width="1" height="1"/>"##);
    assert!(parse(&dag).unwrap().opacity_groups.is_empty());
}

#[test]
fn disjoint_object_ranges_composite_fill_stroke_and_child_overlap_once() {
    let artwork = parse(r#"<g opacity=".5"><rect x="2" y="2" width="12" height="12" fill="red"/><rect x="10" y="2" width="12" height="12" fill="blue"/></g><rect x="24" y="4" width="6" height="8" fill="lime" stroke="red" stroke-width="2" opacity=".5"/>"#).unwrap();
    let raster = crate::svg::rasterize(&artwork, [32, 16]).unwrap();
    for (x, expected) in [
        (6, [128, 0, 0, 128]),
        (12, [0, 0, 128, 128]),
        (18, [0, 0, 128, 128]),
        (24, [128, 0, 0, 128]),
        (27, [0, 128, 0, 128]),
    ] {
        let actual = raster.pixel(x, 8);
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
            "x={x}: {actual:?}, expected {expected:?}"
        );
    }
    let mut invalid = artwork.clone();
    invalid.opacity_groups[1].first_shape = 1;
    assert!(crate::svg::rasterize(&invalid, [32, 16]).is_none());
    let mut opaque = artwork.clone();
    opaque
        .opacity_groups
        .iter_mut()
        .for_each(|group| group.opacity = 1.0);
    let grouped = crate::svg::rasterize(&opaque, [32, 16]).unwrap();
    opaque.opacity_groups.clear();
    assert_eq!(
        grouped.rgba,
        crate::svg::rasterize(&opaque, [32, 16]).unwrap().rgba
    );
    let zero = parse(r#"<g opacity="0"><rect width="8" height="8"/></g>"#).unwrap();
    assert!(
        crate::svg::rasterize(&zero, [32, 16])
            .unwrap()
            .rgba
            .iter()
            .all(|byte| *byte == 0)
    );
}

#[test]
fn percentage_object_opacity_preserves_numeric_scopes_serialization_and_clamp_contract() {
    // This exact old wrapped negative is now a positive domain-expansion control.
    let original = parse_svg(
        "Opacity",
        br#"<svg width="32" height="16"><rect width="8" height="8" opacity="50%"/></svg>"#,
    )
    .unwrap();
    assert_eq!(
        original.opacity_groups,
        vec![SvgOpacityGroup {
            first_shape: 0,
            end_shape: 1,
            opacity: 0.5
        }],
    );
    let percentage = r##"<svg width="32" height="16" opacity="100%"><defs><g id="tile"><rect width="8" height="8"/></g></defs><g opacity="+5e1%"><rect width="8" height="8"/><rect x="8" width="8" height="8" opacity="100%"/></g><use href="#tile" x="16" opacity="25%"/><rect x="24" width="8" height="8" opacity="-25%" style="opacity:150%"/></svg>"##;
    let numeric = r##"<svg width="32" height="16" opacity="1"><defs><g id="tile"><rect width="8" height="8"/></g></defs><g opacity=".5"><rect width="8" height="8"/><rect x="8" width="8" height="8" opacity="1"/></g><use href="#tile" x="16" opacity=".25"/><rect x="24" width="8" height="8" opacity="-.25" style="opacity:1.5"/></svg>"##;
    let percentage = parse_svg("Opacity", percentage.as_bytes()).unwrap();
    let numeric = parse_svg("Opacity", numeric.as_bytes()).unwrap();
    assert_eq!(percentage, numeric);
    assert_eq!(
        serde_json::to_vec(&percentage).unwrap(),
        serde_json::to_vec(&numeric).unwrap()
    );
    assert_eq!(percentage.opacity_groups.len(), 2);
    let root = parse_svg(
        "Opacity",
        br#"<svg width="32" height="16" style="opacity:25%"><rect width="8" height="8"/></svg>"#,
    )
    .unwrap();
    assert_eq!(root.opacity_groups[0].opacity, 0.25);
    let unused = parse(r#"<defs><g opacity="50%"/></defs><rect width="8" height="8"/>"#).unwrap();
    assert!(unused.opacity_groups.is_empty());
    let inherit =
        parse(r#"<g opacity="100%"><rect width="8" height="8" opacity="inherit"/></g>"#).unwrap();
    assert!(inherit.opacity_groups.is_empty());
    for value in ["-25%", "-0%"] {
        let zero = parse(&format!(
            r#"<rect width="8" height="8" opacity="{value}"/>"#
        ))
        .unwrap();
        assert_eq!(zero.opacity_groups[0].opacity.to_bits(), 0.0f64.to_bits());
    }
    assert!(
        !parse(r#"<rect width="8" height="8" opacity="150%"/>"#)
            .unwrap()
            .uses_opacity_groups()
    );
}

#[test]
fn percentage_object_opacity_composites_once_and_rejects_malformed_or_paint_percentages() {
    let artwork = parse(r#"<g opacity="50%"><rect x="2" y="2" width="12" height="12" fill="red"/><rect x="10" y="2" width="12" height="12" fill="blue"/></g><rect x="24" y="4" width="6" height="8" fill="lime" stroke="red" stroke-width="2" opacity="25%"/>"#).unwrap();
    let raster = crate::svg::rasterize(&artwork, [32, 16]).unwrap();
    for (x, expected) in [
        (6, [128, 0, 0, 128]),
        (12, [0, 0, 128, 128]),
        (18, [0, 0, 128, 128]),
        (24, [64, 0, 0, 64]),
        (27, [0, 64, 0, 64]),
    ] {
        let actual = raster.pixel(x, 8);
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
            "x={x}: {actual:?}"
        );
    }
    for value in [
        "50%%",
        "50 %",
        "50.%",
        "NaN%",
        "1e309%",
        "1000001%",
        "calc(50%)",
        "var(--opacity)",
    ] {
        assert!(
            parse(&format!(
                r#"<rect width="8" height="8" opacity="{value}"/>"#
            ))
            .is_err(),
            "{value}"
        );
    }
    for body in [
        r#"<rect width="8" height="8" fill-opacity="50%"/>"#,
        r#"<rect width="8" height="8" stroke="red" stroke-opacity="50%"/>"#,
        r#"<g opacity="50%"><rect width="8" height="8" opacity="50%"/></g>"#,
        r#"<defs><g opacity="0%"><g opacity="50%"/></g></defs><rect width="8" height="8"/>"#,
    ] {
        assert!(parse(body).is_err(), "{body}");
    }
}
