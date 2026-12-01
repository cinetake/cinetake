//! Literal axes/order/reflection controls through existing import/raster/persistence.
use super::*;
use crate::{svg, svg_import::parse_svg};
use ct_model::{Clip, ClipSource, Project, Time};
use std::sync::Arc;

const FIXTURE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="48"><defs><clipPath id="crop" clipPathUnits="userSpaceOnUse" transform="translate(28 10) scale(-2 .5)"><rect x="2" y="4" width="8" height="12"/></clipPath><rect id="tile" x="8" y="8" width="24" height="16" transform="translate(4 6)" fill="red" stroke="blue" stroke-width="4" clip-path="url(#crop)"/></defs><use href="#tile"/><rect x="52" y="2" width="8" height="8" fill="lime"/></svg>"##;
fn source(transform: Option<&str>, rect: &str, used: bool) -> String {
    let transform = transform
        .map(|value| format!(r#" transform="{value}""#))
        .unwrap_or_default();
    let clip = if used {
        r##" clip-path="url(#crop)""##
    } else {
        ""
    };
    format!(
        r#"<svg width="64" height="48"><defs><clipPath id="crop"{transform}>{rect}</clipPath></defs><rect width="40" height="32" fill="red"{clip}/></svg>"#
    )
}
fn embedded_project(artwork: ct_model::svg::SvgArtwork) -> Project {
    let mut project = Project::default();
    project.settings.canvas = artwork.viewport;
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Svg(Arc::new(artwork)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project
}

#[test]
fn clip_path_axis_transform_reflection_order_identity_and_embedded42_raster_are_exact() {
    let raw = FIXTURE.as_bytes().to_vec();
    let artwork = parse_svg("Generated axis clip", &raw).unwrap();
    assert_eq!(raw, FIXTURE.as_bytes());
    assert_eq!(artwork.shapes.len(), 2);
    assert_eq!(
        artwork.clip_rects,
        vec![SvgClipRect {
            shape: 0,
            rect: [8.0, 12.0, 16.0, 6.0]
        }]
    );
    assert_eq!(
        artwork.shapes[0].transform,
        [1.0, 0.0, 0.0, 1.0, 4.0, 6.0],
        "leaf placement stays outside clipPath mapping"
    );
    let raster = svg::rasterize(&artwork, [64, 48]).unwrap();
    for (x, y, wanted) in [
        (13, 21, [0, 0, 255, 255]),
        (20, 21, [255, 0, 0, 255]),
        (56, 6, [0, 255, 0, 255]),
    ] {
        assert_eq!(raster.pixel(x, y), wanted, "interior {x},{y}");
    }
    for (x, y) in [(30, 21), (20, 16), (10, 21), (20, 26)] {
        assert_eq!(raster.pixel(x, y), [0; 4], "clipped {x},{y}");
    }
    let project = embedded_project(artwork);
    assert_eq!(project.required_version(), 42);
    let json = project.to_json(None).unwrap();
    assert_eq!(Project::from_json(&json, None).unwrap(), project);
    let mut lower: serde_json::Value = serde_json::from_str(&json).unwrap();
    lower["version"] = 41.into();
    assert!(Project::from_json(&lower.to_string(), None).is_err());
    let rectangle = r#"<rect x="1" y="2" width="6" height="7"/>"#;
    for (transform, wanted) in [
        ("translate(3 4) scale(2 3)", [5.0, 10.0, 12.0, 21.0]),
        ("scale(2 3) translate(3 4)", [8.0, 18.0, 12.0, 21.0]),
        ("matrix(-2 0 0 -3 10 20)", [-4.0, -7.0, 12.0, 21.0]),
    ] {
        let artwork = parse_svg(
            "Literal transform order",
            source(Some(transform), rectangle, true).as_bytes(),
        )
        .unwrap();
        assert_eq!(artwork.clip_rects[0].rect, wanted, "{transform}");
    }
    let rectangle = r#"<rect x="-0" y="2" width="6" height="7"/>"#;
    let old = parse_svg("Old identity", source(None, rectangle, true).as_bytes()).unwrap();
    for transform in ["matrix(1 0 0 1 0 0)", "translate(0 0) scale(1 1)"] {
        let identity = parse_svg(
            "Old identity",
            source(Some(transform), rectangle, true).as_bytes(),
        )
        .unwrap();
        assert_eq!(
            serde_json::to_vec(&identity).unwrap(),
            serde_json::to_vec(&old).unwrap()
        );
        assert_eq!(
            identity.clip_rects[0].rect[0].to_bits(),
            old.clip_rects[0].rect[0].to_bits()
        );
    }
    let unused = parse_svg(
        "Unused clip transform",
        source(Some("translate(3 4) scale(2 3)"), rectangle, false).as_bytes(),
    )
    .unwrap();
    assert!(unused.clip_rects.is_empty());
    assert_eq!(embedded_project(unused).required_version(), 21);
}

#[test]
fn clip_path_axis_transform_rejects_off_diagonal_collapsed_bounds_and_invalid_unused_rects() {
    let rectangle = r#"<rect x="1" y="2" width="6" height="7"/>"#;
    for transform in [
        "matrix(1 0.0000000000000001 0 1 0 0)",
        "matrix(1 0 0.0000000000000001 1 0 0)",
        "rotate(90)",
        "skewX(1)",
        "scale(0 1)",
        "scale(-0 1)",
        "scale(1e-100 1)",
        "scale(1000001)",
        "translate(1000000 0)",
        "translate(100000 0) scale(.0001 1)",
    ] {
        for used in [false, true] {
            assert!(
                parse_svg(
                    "Invalid axis transform",
                    source(Some(transform), rectangle, used).as_bytes()
                )
                .is_err(),
                "{transform},used{used}"
            );
        }
    }
    let excessive = "scale(1) ".repeat(129);
    assert!(
        parse_svg(
            "Existing transform work limit",
            source(Some(&excessive), rectangle, false).as_bytes()
        )
        .is_err()
    );
    for rectangle in [
        r#"<rect width="0" height="7"/>"#,
        r#"<rect x="999999" width="6" height="7"/>"#,
        r#"<rect width="6" height="7" transform="rotate(1)"/>"#,
    ] {
        assert!(
            parse_svg(
                "Original and child guards",
                source(Some("translate(-100 0) scale(.5)"), rectangle, false).as_bytes()
            )
            .is_err(),
            "{rectangle}"
        );
    }
}
