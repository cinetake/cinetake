//! Literal parent*child composition through the unchanged rectangle raster path.
use super::*;
use crate::{svg, svg_import::parse_svg};
use ct_model::{Clip, ClipSource, Project, Time};
use std::sync::Arc;

const FIXTURE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="48"><defs><clipPath id="crop" clipPathUnits="userSpaceOnUse" transform="translate(28 10)"><rect x="2" y="4" width="8" height="12" transform="scale(-2 .5)"/></clipPath><rect id="tile" x="8" y="8" width="24" height="16" transform="translate(4 6)" fill="red" stroke="blue" stroke-width="4" clip-path="url(#crop)"/></defs><use href="#tile"/><rect x="52" y="2" width="8" height="8" fill="lime"/></svg>"##;

fn source(parent: Option<&str>, rectangle: &str, used: bool) -> String {
    let parent = parent
        .map(|value| format!(r#" transform="{value}""#))
        .unwrap_or_default();
    let clip = if used {
        r##" clip-path="url(#crop)""##
    } else {
        ""
    };
    format!(
        r#"<svg width="64" height="48"><defs><clipPath id="crop"{parent}>{rectangle}</clipPath></defs><rect width="40" height="32" fill="red"{clip}/></svg>"#
    )
}

#[test]
fn child_clip_transform_composes_parent_first_preserves_identity_and_embeds_existing42() {
    let raw = FIXTURE.as_bytes().to_vec();
    let artwork = parse_svg("Child clip transform", &raw).unwrap();
    assert_eq!(raw, FIXTURE.as_bytes());
    assert_eq!(artwork.shapes.len(), 2);
    assert_eq!(
        artwork.clip_rects,
        vec![SvgClipRect {
            shape: 0,
            rect: [8.0, 12.0, 16.0, 6.0]
        }]
    );
    assert_eq!(artwork.shapes[0].transform, [1.0, 0.0, 0.0, 1.0, 4.0, 6.0]);
    let raster = svg::rasterize(&artwork, [64, 48]).unwrap();
    for (x, y, wanted) in [
        (13, 21, [0, 0, 255, 255]),
        (20, 21, [255, 0, 0, 255]),
        (56, 6, [0, 255, 0, 255]),
        (30, 21, [0; 4]),
        (20, 16, [0; 4]),
    ] {
        assert_eq!(raster.pixel(x, y), wanted, "literal {x},{y}");
    }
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
    assert_eq!(project.required_version(), 42);
    let json = project.to_json(None).unwrap();
    assert_eq!(Project::from_json(&json, None).unwrap(), project);

    let rectangle =
        |child| format!(r#"<rect x="1" y="2" width="6" height="7" transform="{child}"/>"#);
    for (parent, child, expected) in [
        (None, "scale(2)", [2.0, 4.0, 12.0, 14.0]),
        (
            Some("translate(3 4) scale(2 3)"),
            "translate(5 6)",
            [15.0, 28.0, 12.0, 21.0],
        ),
        (
            Some("matrix(1 0 1 1 5 7)"),
            "matrix(1 0 -1 1 3 4)",
            [13.0, 13.0, 6.0, 7.0],
        ),
    ] {
        let artwork = parse_svg(
            "Literal composition",
            source(parent, &rectangle(child), true).as_bytes(),
        )
        .unwrap();
        assert_eq!(artwork.clip_rects[0].rect, expected, "{parent:?} * {child}");
    }
    let original = r#"<rect x="-0" y="2" width="6" height="7"/>"#;
    let old = parse_svg("Identity", source(None, original, true).as_bytes()).unwrap();
    let child = r#"<rect x="-0" y="2" width="6" height="7" transform="matrix(1 0 -1 1 0 0)"/>"#;
    let identity = parse_svg(
        "Identity",
        source(Some("matrix(1 0 1 1 0 0)"), child, true).as_bytes(),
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

    // The two exact former explicit scale(2) negative inputs are now admitted.
    let former_axis = source(
        Some("translate(-100 0) scale(.5)"),
        r#"<rect width="6" height="7" transform="scale(2)"/>"#,
        false,
    );
    assert!(
        parse_svg("Original and child guards", former_axis.as_bytes())
            .unwrap()
            .clip_rects
            .is_empty()
    );
    let former_plain = r#"<svg width="96" height="64" viewBox="0 0 48 32"><defs><clipPath id="crop"><rect x="1px" y="2" width="6" transform="scale(2)" height="7px"/></clipPath></defs><rect width="8" height="8"/></svg>"#;
    assert!(
        parse_svg("Invalid unused clip", former_plain.as_bytes())
            .unwrap()
            .clip_rects
            .is_empty()
    );
}

#[test]
fn child_clip_transform_keeps_final_off_diagonal_original_bounds_and_unused_guards() {
    for transform in [
        "rotate(1)",
        "matrix(1 0.0000000000000001 0 1 0 0)",
        "skewX(1)",
        "scale(0 1)",
        "scale(-0 1)",
        "scale(1e-100 1)",
        "scale(1000001)",
        "translate(1000000 0)",
        "translate(100000 0) scale(.0001 1)",
    ] {
        let rectangle =
            format!(r#"<rect x="1" y="2" width="6" height="7" transform="{transform}"/>"#);
        for used in [false, true] {
            assert!(
                parse_svg(
                    "Invalid child transform",
                    source(Some("translate(3 4)"), &rectangle, used).as_bytes()
                )
                .is_err(),
                "{transform}, used{used}"
            );
        }
    }
    let excessive = "scale(1) ".repeat(129);
    let rectangle = format!(r#"<rect width="6" height="7" transform="{excessive}"/>"#);
    assert!(
        parse_svg(
            "Bounded child transform",
            source(None, &rectangle, false).as_bytes()
        )
        .is_err()
    );
    for rectangle in [
        r#"<rect x="999999" width="6" height="7" transform="translate(-999999)"/>"#,
        r#"<rect width="6" height="7" rx="1" transform="scale(2)"/>"#,
        r#"<rect width="6" height="7" fill="red" transform="scale(2)"/>"#,
        r#"<rect width="6" height="7" style="transform:scale(2)"/>"#,
    ] {
        assert!(
            parse_svg(
                "Unchanged child profile",
                source(None, rectangle, false).as_bytes()
            )
            .is_err(),
            "{rectangle}"
        );
    }
}
