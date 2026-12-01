use super::super::*;

const GRADIENT: &str = r#"<linearGradient id="g" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="16px" y2="0"><stop offset="0" stop-color="red"/><stop offset=".5" stop-color="lime" stop-opacity="1"/><stop offset="100%" stop-color="blue"/></linearGradient>"#;

fn source(definitions: &str, body: &str) -> String {
    format!(r#"<svg width="64" height="16"><defs>{definitions}</defs>{body}</svg>"#)
}

#[test]
fn local_gradient_fill_stroke_and_forward_use_normalize_to_independent_editable_rows() {
    let svg = format!(
        r##"<svg width="64" height="16" viewBox="0 0 32 8"><use href="#tile" fill="url(#g)" stroke="url(#g)" stroke-width="1" stroke-opacity=".25"/><use href="#tile" x="16" style="fill:url(#g);fill-opacity:.5"/><defs>{GRADIENT}<rect id="tile" width="16" height="8"/></defs></svg>"##
    );
    let bytes = svg.as_bytes().to_vec();
    let artwork = parse_svg("Gradients", &bytes).unwrap();
    assert_eq!(
        bytes.as_slice(),
        svg.as_bytes(),
        "source bytes are not rewritten"
    );
    assert_eq!(artwork.shapes.len(), 2);
    assert_eq!(artwork.gradients.len(), 3);
    assert_eq!(artwork.gradients[0], artwork.gradients[1]);
    assert_eq!(artwork.gradients[0], artwork.gradients[2]);
    assert_eq!(artwork.gradients[0].as_linear().unwrap().start, [0.0, 0.0]);
    assert_eq!(artwork.gradients[0].as_linear().unwrap().end, [16.0, 0.0]);
    assert_eq!(artwork.gradients[0].stops()[1].offset, 0.5);
    assert_eq!(artwork.gradients[0].stops()[2].offset, 1.0);
    assert_eq!(artwork.gradients[0].stops()[1].color(), [0, 255, 0, 255]);
    let fill = artwork.shapes[0].fill.unwrap().paint;
    let stroke = artwork.shapes[0].stroke.unwrap().paint;
    assert_eq!(fill.gradient, Some(0));
    assert_eq!(stroke.gradient, Some(1));
    assert_eq!(artwork.shapes[1].fill.unwrap().paint.gradient, Some(2));
    assert_eq!(fill.original, [255; 4]);
    assert_eq!(fill.override_color, None);
    assert_eq!(fill.opacity, 1.0);
    assert_eq!(stroke.opacity, 0.25);
    assert_eq!(artwork.shapes[1].fill.unwrap().paint.opacity, 0.5);
    assert_eq!(artwork.shapes[0].transform, [2.0, 0.0, 0.0, 2.0, 0.0, 0.0]);
    assert_eq!(artwork.shapes[1].transform, [2.0, 0.0, 0.0, 2.0, 32.0, 0.0]);
    let mut edited = artwork.clone();
    edited.gradients[0].stops_mut()[0].override_color = Some([1, 2, 3, 255]);
    edited.validate().unwrap();
    assert_eq!(edited.gradients[1], artwork.gradients[1]);
    assert_eq!(edited.gradients[2], artwork.gradients[2]);

    let plain = r#"<svg width="64" height="16"><rect width="8" height="8" fill="red"/></svg>"#;
    let unused = source(GRADIENT, r#"<rect width="8" height="8" fill="red"/>"#);
    let plain = parse_svg("Solids", plain.as_bytes()).unwrap();
    let unused = parse_svg("Solids", unused.as_bytes()).unwrap();
    assert_eq!(
        unused, plain,
        "an unused valid definition adds no embedded state"
    );
    assert_eq!(
        serde_json::to_vec(&unused).unwrap(),
        serde_json::to_vec(&plain).unwrap()
    );
}

#[test]
fn strict_gradient_definitions_stops_and_literal_reference_profile_refuse_even_unused() {
    let visible = r#"<rect width="8" height="8"/>"#;
    for invalid in [
        GRADIENT.replace(r#" gradientUnits="userSpaceOnUse""#, ""),
        GRADIENT.replace("userSpaceOnUse", "objectBoundingBox"),
        GRADIENT.replace(r#"x2="16px""#, r#"x2="100%""#),
        GRADIENT.replace(r#"x2="16px""#, r#"x2="16" gradientTransform="scale(0)""#),
        GRADIENT.replace(r#"id="g""#, r##"id="g" href="#other""##),
        GRADIENT.replace(r#"id="g""#, r#"id="g" spreadMethod="mirror""#),
        GRADIENT.replace(r#"stop-color="red""#, r#"stop-color="currentColor""#),
        GRADIENT.replace(r#"stop-color="red""#, r#"stop-color="rgba(255,0,0,.5)""#),
        GRADIENT.replace(r#"stop-color="red""#, r#"stop-color="rgba(255,0,0,.9999)""#),
        GRADIENT.replace(r#"stop-color="red""#, r##"stop-color="#ff0000ff""##),
        GRADIENT.replace(r#"stop-color="red""#, r#"style="stop-color:currentColor""#),
        GRADIENT.replace(r#"stop-opacity="1""#, r#"stop-opacity="100%""#),
        GRADIENT.replace(r#"offset="100%""#, r#"offset="100 %""#),
        GRADIENT.replace(r#"offset=".5""#, r#"offset="-.5""#),
        GRADIENT.replace(r#"offset=".5""#, r#"offset="0""#),
        GRADIENT.replace(
            r#"<stop offset=".5" stop-color="lime" stop-opacity="1"/>"#,
            r#"<stop offset=".5" stop-color="lime"/><stop offset=".500000001" stop-color="red"/>"#,
        ),
        format!("<g>{GRADIENT}</g>"),
    ] {
        let svg = source(&invalid, visible);
        assert!(
            parse_svg("Unused invalid gradient", svg.as_bytes()).is_err(),
            "{invalid}"
        );
    }
    for paint in [
        "url(#absent)",
        "url( #g)",
        "url('#g')",
        "url(#%67)",
        "url(#g) red",
        "url(other.svg#g)",
    ] {
        let svg = source(
            GRADIENT,
            &format!(r#"<rect width="8" height="8" fill="{paint}"/>"#),
        );
        assert!(
            parse_svg("Unsupported paint", svg.as_bytes()).is_err(),
            "{paint}"
        );
    }
    for definitions in [
        r#"<rect id="g" width="2" height="2"/>"#.to_owned(),
        format!("{GRADIENT}{GRADIENT}"),
        GRADIENT.replace("linearGradient", "radialGradient"),
    ] {
        let svg = source(
            &definitions,
            r##"<rect width="8" height="8" fill="url(#g)"/>"##,
        );
        assert!(parse_svg("Wrong or duplicate target", svg.as_bytes()).is_err());
    }
}

#[test]
fn imported_user_space_pad_gradient_has_literal_srgb_pixels_without_source_resources() {
    let svg = br##"<svg width="24" height="8"><defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x1="8.5" y1="0" x2="16.5" y2="0" spreadMethod="pad"><stop offset="0%" stop-color="#000"/><stop offset="1" stop-color="#FFFFFF"/></linearGradient></defs><rect width="24" height="8" fill="url(#g)"/></svg>"##;
    let artwork = parse_svg("Literal sRGB", svg).unwrap();
    let raster = crate::svg::rasterize(&artwork, [24, 8]).unwrap();
    for (x, value) in [(0, 0_u8), (8, 0), (10, 64), (12, 128), (16, 255), (23, 255)] {
        let pixel = raster.pixel(x, 4);
        assert!(
            pixel[..3].iter().all(|byte| byte.abs_diff(value) <= 1),
            "x={x}: {pixel:?}"
        );
        assert_eq!(pixel[3], 255);
    }
}

mod spread;

#[path = "tests/radial.rs"]
mod radial;

#[path = "tests/focal.rs"]
mod focal;

#[path = "tests/linear_transform.rs"]
mod linear_transform;

#[path = "tests/stop_opacity.rs"]
mod stop_opacity;

#[path = "tests/stop_style.rs"]
mod stop_style;
