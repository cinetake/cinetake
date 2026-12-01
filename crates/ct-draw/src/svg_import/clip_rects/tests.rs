//! Resolved leaf ownership and strict unused-resource admission, without rendering.
use super::*;
use crate::svg_import::parse_svg;

const CLIP: &str = r#"<clipPath id="crop"><rect x="1px" y="2" width="6" height="7px"/></clipPath>"#;
const GRADIENT: &str = r#"<linearGradient id="g" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="16" y2="0"><stop offset="0" stop-color="red"/><stop offset="1" stop-color="blue"/></linearGradient>"#;
const TILE: &str = r##"<rect id="tile" width="16" height="12" transform="translate(3 4)" fill="red" stroke="blue" stroke-width="2" clip-path="url(#crop)"/>"##;

fn source(definitions: &str, body: &str) -> String {
    format!(
        r#"<svg width="96" height="64" viewBox="0 0 48 32"><defs>{definitions}</defs>{body}</svg>"#
    )
}

#[test]
fn rectangular_clip_import_resolves_actual_leaf_indices_local_use_and_strict_unused_profile() {
    let definitions = format!(
        r##"{CLIP}{GRADIENT}{TILE}<rect id="unpainted" width="8" height="8" fill="none" stroke="none" clip-path="url(#crop)"/><rect id="empty" width="0" height="8" clip-path="url(#crop)"/>"##
    );
    let svg = source(
        &definitions,
        r##"<rect width="2" height="2" fill="lime"/><use href="#unpainted"/><use href="#empty"/><use href="#tile" x="2" y="1" transform="scale(2)"/><use href="#tile" x="20" y="2"/><rect width="8" height="8" fill="url(#g)" clip-path="url(#crop)"/><rect width="4" height="4" clip-path="none"/>"##,
    );
    let bytes = svg.as_bytes().to_vec();
    let artwork = parse_svg("Leaf clip ownership", &bytes).unwrap();
    assert_eq!(bytes, svg.as_bytes());
    assert_eq!(
        artwork.shapes.len(),
        5,
        "definitions and unpainted/empty leaves add no shape"
    );
    assert_eq!(
        artwork.clip_rects,
        vec![
            SvgClipRect {
                shape: 1,
                rect: [1.0, 2.0, 6.0, 7.0]
            },
            SvgClipRect {
                shape: 2,
                rect: [1.0, 2.0, 6.0, 7.0]
            },
            SvgClipRect {
                shape: 3,
                rect: [1.0, 2.0, 6.0, 7.0]
            },
        ]
    );
    assert_eq!(
        artwork.shapes[1].transform,
        [4.0, 0.0, 0.0, 4.0, 20.0, 20.0]
    );
    assert_eq!(
        artwork.shapes[2].transform,
        [2.0, 0.0, 0.0, 2.0, 46.0, 12.0]
    );
    assert_eq!(
        artwork.gradients.len(),
        1,
        "existing gradient materialization remains independent"
    );
    let mut edited = artwork.clone();
    edited.shapes[1].fill.as_mut().unwrap().paint.override_color = Some([9, 8, 7, 255]);
    edited.validate().unwrap();
    assert_eq!(edited.clip_rects, artwork.clip_rects);
    assert_eq!(edited.shapes[2], artwork.shapes[2]);

    let plain = source("", r#"<rect width="8" height="8"/>"#);
    let unused = source(CLIP, r#"<rect width="8" height="8" clip-path="none"/>"#);
    let plain = parse_svg("Unused clip", plain.as_bytes()).unwrap();
    let unused = parse_svg("Unused clip", unused.as_bytes()).unwrap();
    assert_eq!(plain, unused);
    assert!(unused.clip_rects.is_empty());
    assert_eq!(
        serde_json::to_vec(&plain).unwrap(),
        serde_json::to_vec(&unused).unwrap()
    );
    for units in ["", r#" clipPathUnits="userSpaceOnUse""#] {
        let definition =
            format!(r#"<clipPath id="crop"{units}><rect width="6px" height="7"/></clipPath>"#);
        let used = source(&definition, r##"<circle r="8" clip-path="url(#crop)"/>"##);
        let used = parse_svg("Default clip coordinates", used.as_bytes()).unwrap();
        assert_eq!(
            used.clip_rects,
            vec![SvgClipRect {
                shape: 0,
                rect: [0.0, 0.0, 6.0, 7.0]
            }]
        );
    }

    for invalid in [
        CLIP.replace(
            r#"id="crop""#,
            r#"id="crop" clipPathUnits="objectBoundingBox""#,
        ),
        CLIP.replace(r#"width="6""#, r#"width="0""#),
        CLIP.replace(r#"width="6""#, r#"width="-1""#),
        CLIP.replace(r#"width="6""#, r#"width="50%""#),
        CLIP.replace(r#"x="1px""#, r#"x="999999.5""#),
        CLIP.replace(r#"x="1px""#, r#"x="999999""#)
            .replace(r#"width="6""#, r#"width=".0001""#),
        CLIP.replace(r#"width="6""#, r#"width="6" rx="1""#),
        CLIP.replace(r#"width="6""#, r#"width="6" transform="rotate(1)""#),
        CLIP.replace(r#"width="6""#, r#"width="6" fill="red""#),
        CLIP.replace(r#"width="6""#, r#"width="6" style="fill:red""#),
        CLIP.replace("</clipPath>", r#"<rect width="1" height="1"/></clipPath>"#),
        CLIP.replace("<rect ", "<circle "),
        CLIP.replace("</clipPath>", "extra</clipPath>"),
        CLIP.replace("<rect ", r#"<rect xmlns="urn:foreign" "#),
        format!("<g>{CLIP}</g>"),
    ] {
        let svg = source(&invalid, r#"<rect width="8" height="8"/>"#);
        assert!(
            parse_svg("Invalid unused clip", svg.as_bytes()).is_err(),
            "{invalid}"
        );
    }
    for reference in [
        "url(#missing)",
        "url(#g)",
        "url(other.svg#crop)",
        "url(#%63rop)",
        "url( #crop)",
        "url('#crop')",
        "url(#crop) none",
    ] {
        let svg = source(
            &format!("{CLIP}{GRADIENT}"),
            &format!(r#"<rect width="8" height="8" clip-path="{reference}"/>"#),
        );
        assert!(
            parse_svg("Invalid clip reference", svg.as_bytes()).is_err(),
            "{reference}"
        );
    }
    for body in [
        r##"<g clip-path="url(#crop)"><rect width="8" height="8"/></g>"##,
        r##"<use href="#tile" clip-path="none"/>"##,
        r##"<rect width="8" height="8" style="clip-path:url(#crop)"/>"##,
        r##"<use href="#crop"/>"##,
        r##"<rect width="8" height="8" fill="url(#crop)"/>"##,
    ] {
        assert!(
            parse_svg(
                "Unsupported clip scope",
                source(&format!("{CLIP}{TILE}"), body).as_bytes()
            )
            .is_err(),
            "{body}"
        );
    }
    let outside_defs = source("", CLIP);
    assert!(parse_svg("Clip outside defs", outside_defs.as_bytes()).is_err());
    let duplicate = source(&format!("{CLIP}{CLIP}"), r#"<rect width="8" height="8"/>"#);
    assert!(parse_svg("Duplicate clip ID", duplicate.as_bytes()).is_err());
    let many = source(
        &format!("{CLIP}{TILE}"),
        &r##"<use href="#tile"/>"##.repeat(512),
    );
    let many = parse_svg("Bounded clipped instances", many.as_bytes()).unwrap();
    assert_eq!(many.shapes.len(), 512);
    assert_eq!(many.clip_rects.len(), 512);
    assert!(
        many.clip_rects
            .iter()
            .enumerate()
            .all(|(index, clip)| clip.shape == index)
    );
    let excessive = source(
        &format!("{CLIP}{TILE}"),
        &r##"<use href="#tile"/>"##.repeat(513),
    );
    assert!(
        parse_svg("Too many clipped instances", excessive.as_bytes())
            .unwrap_err()
            .contains("512 painted shapes")
    );
}
