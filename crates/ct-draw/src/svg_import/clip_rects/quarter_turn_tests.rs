//! Literal exact matrix axes, composed corners and the unchanged rectangle raster.
use super::*;
use crate::{svg, svg_import::parse_svg};
use ct_model::{Clip, ClipSource, Project, Time};
use std::sync::Arc;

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
        r#"<svg width="64" height="48"><defs><clipPath id="crop"{parent}>{rectangle}</clipPath></defs><rect width="64" height="48" fill="red"{clip}/></svg>"#
    )
}

#[test]
fn clip_quarter_turn_matrices_map_literal90_270_and_reflected_axes_to_raster_rectangles() {
    let rectangle = r#"<rect x="2" y="4" width="8" height="12"/>"#;
    for (matrix, wanted, inside, outside) in [
        (
            "matrix(0 1 -1 0 40 8)",
            [24.0, 10.0, 12.0, 8.0],
            [28, 14],
            [20, 14],
        ),
        (
            "matrix(0 -1 1 0 8 32)",
            [12.0, 22.0, 12.0, 8.0],
            [18, 26],
            [8, 26],
        ),
        (
            "matrix(0 2 3 0 0 0)",
            [12.0, 4.0, 36.0, 16.0],
            [30, 12],
            [30, 24],
        ),
        (
            "matrix(0 -2 -3 0 60 40)",
            [12.0, 20.0, 36.0, 16.0],
            [30, 28],
            [30, 14],
        ),
    ] {
        let artwork = parse_svg(
            "Exact quarter-turn clip",
            source(Some(matrix), rectangle, true).as_bytes(),
        )
        .unwrap();
        assert_eq!(
            artwork.clip_rects,
            vec![SvgClipRect {
                shape: 0,
                rect: wanted
            }],
            "{matrix}"
        );
        let raster = svg::rasterize(&artwork, [64, 48]).unwrap();
        assert_eq!(
            raster.pixel(inside[0], inside[1]),
            [255, 0, 0, 255],
            "interior {matrix}"
        );
        assert_eq!(
            raster.pixel(outside[0], outside[1]),
            [0; 4],
            "outside clip {matrix}"
        );
    }
}

#[test]
fn clip_quarter_turn_child_parent_order_identity_bytes_and_existing42_reopen_are_exact() {
    let child = r#"<rect x="2" y="4" width="8" height="12" transform="matrix(0 1 -1 0 40 8)"/>"#;
    let artwork = parse_svg(
        "Parent times child",
        source(Some("translate(4 6)"), child, true).as_bytes(),
    )
    .unwrap();
    assert_eq!(artwork.clip_rects[0].rect, [28.0, 16.0, 12.0, 8.0]);
    let reverse = r#"<rect x="2" y="4" width="8" height="12" transform="translate(4 6)"/>"#;
    let reversed = parse_svg(
        "Reverse order",
        source(Some("matrix(0 1 -1 0 40 8)"), reverse, true).as_bytes(),
    )
    .unwrap();
    assert_eq!(reversed.clip_rects[0].rect, [18.0, 14.0, 12.0, 8.0]);
    let original = [-0.0, 2.0, 6.0, 7.0];
    let identity = bake(
        original,
        Some("matrix(0 1 -1 0 40 8)"),
        Some("matrix(0 -1 1 0 -8 40)"),
    )
    .unwrap();
    assert_eq!(identity.map(f64::to_bits), original.map(f64::to_bits));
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
}

#[test]
fn clip_quarter_turn_rejects_nonaxis_degenerate_tiny_and_budget_breaches_even_unused() {
    let rectangle = r#"<rect x="2" y="4" width="8" height="12"/>"#;
    for matrix in [
        "matrix(0.0000000000000001 1 -1 0 40 8)",
        "matrix(0 1 -1 0.0000000000000001 40 8)",
        "matrix(0 0 -1 0 40 8)",
        "matrix(0 -0 -1 0 40 8)",
        "matrix(0 1e-100 -1 0 40 8)",
        "matrix(0 .0001 -1 0 40 100000)",
        "matrix(0 1 100000 0 0 0)",
        "matrix(0 1 -1 0 1000001 0)",
        "rotate(90)",
        "rotate(270)",
    ] {
        for used in [false, true] {
            assert!(
                parse_svg(
                    "Invalid exact clip axes",
                    source(Some(matrix), rectangle, used).as_bytes()
                )
                .is_err(),
                "{matrix},used{used}"
            );
        }
    }
    // A valid final rectangle cannot rescue an invalid original source rectangle.
    let invalid = r#"<rect x="999999" y="2" width="6" height="7"/>"#;
    assert!(
        parse_svg(
            "Original bounds precede mapping",
            source(Some("matrix(0 .5 -.5 0 10 -499999.5)"), invalid, false).as_bytes()
        )
        .is_err()
    );
    assert!(bake([2.0, 4.0, 0.0, 12.0], Some("matrix(0 1 -1 0 40 8)"), None).is_err());
}
