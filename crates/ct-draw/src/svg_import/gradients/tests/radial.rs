//! Explicit concentric user-space definitions, with the shared bounded paint profile.
use super::*;
use ct_model::svg::SvgGradientSpread;

const RADIAL: &str = r#"<radialGradient id="r" gradientUnits="userSpaceOnUse" cx="8px" cy="8" r="8px"><stop offset="0" stop-color="red"/><stop offset="100%" stop-color="blue"/></radialGradient>"#;

#[test]
fn concentric_radial_modes_and_local_uses_keep_separate_editable_fill_stroke_rows() {
    for (token, spread) in [
        (None, SvgGradientSpread::Pad),
        (Some("pad"), SvgGradientSpread::Pad),
        (Some(" repeat "), SvgGradientSpread::Repeat),
        (Some("reflect"), SvgGradientSpread::Reflect),
    ] {
        let radial = match token {
            None => RADIAL.to_owned(),
            Some("pad") => RADIAL.replace(
                r#"id="r""#,
                r#"id="r" spreadMethod="pad" fx="8" fy="8px" fr="0px""#,
            ),
            Some(token) => {
                RADIAL.replace(r#"id="r""#, &format!(r#"id="r" spreadMethod="{token}""#))
            }
        };
        let definitions = format!(r#"{GRADIENT}{radial}<rect id="tile" width="16" height="16"/>"#);
        let svg = source(
            &definitions,
            r##"<use href="#tile" fill="url(#r)" stroke="url(#r)" stroke-width="1" stroke-opacity=".25"/><use href="#tile" x="16" fill="url(#r)" fill-opacity=".5"/><rect x="32" width="16" height="16" fill="url(#g)"/>"##,
        );
        let bytes = svg.as_bytes().to_vec();
        let artwork = parse_svg("Radial modes", &bytes).unwrap();
        assert_eq!(bytes, svg.as_bytes());
        assert_eq!(artwork.shapes.len(), 3);
        assert_eq!(artwork.gradients.len(), 4);
        for gradient in &artwork.gradients[..3] {
            let radial = gradient.as_radial().unwrap();
            assert_eq!(radial.center, [8.0, 8.0]);
            assert_eq!(radial.radius, 8.0);
            assert_eq!(gradient.spread(), spread);
            assert_eq!(gradient.stops().len(), 2);
            assert_eq!(gradient.stops()[0].original, [255, 0, 0, 255]);
            assert_eq!(gradient.stops()[1].original, [0, 0, 255, 255]);
            assert!(
                gradient
                    .stops()
                    .iter()
                    .all(|stop| stop.override_color.is_none())
            );
        }
        assert!(artwork.gradients[3].as_linear().is_some());
        assert_eq!(artwork.gradients[0], artwork.gradients[1]);
        assert_eq!(artwork.gradients[0], artwork.gradients[2]);
        assert_eq!(artwork.shapes[0].fill.unwrap().paint.gradient, Some(0));
        assert_eq!(artwork.shapes[0].stroke.unwrap().paint.gradient, Some(1));
        assert_eq!(artwork.shapes[1].fill.unwrap().paint.gradient, Some(2));
        assert_eq!(artwork.shapes[2].fill.unwrap().paint.gradient, Some(3));
        assert_eq!(artwork.shapes[0].stroke.unwrap().paint.opacity, 0.25);
        assert_eq!(artwork.shapes[1].fill.unwrap().paint.opacity, 0.5);
        assert_eq!(artwork.shapes[1].transform, [1.0, 0.0, 0.0, 1.0, 16.0, 0.0]);
        let json = serde_json::to_value(&artwork.gradients[0]).unwrap();
        assert_eq!(json["center"], serde_json::json!([8.0, 8.0]));
        assert_eq!(json["radius"], 8.0);
        assert!(json.get("start").is_none());
        assert!(json.get("end").is_none());
        assert!(json.get("kind").is_none());
        if spread == SvgGradientSpread::Pad {
            assert!(json.get("spread").is_none());
        }
        let mut edited = artwork.clone();
        edited.gradients[0].stops_mut()[0].override_color = Some([1, 2, 3, 255]);
        edited.validate().unwrap();
        assert_ne!(edited.gradients[0], artwork.gradients[0]);
        assert_eq!(edited.gradients[1..], artwork.gradients[1..]);
    }
    let plain = parse_svg(
        "Unused radial",
        br#"<svg width="64" height="16"><rect width="8" height="8"/></svg>"#,
    )
    .unwrap();
    let unused = source(RADIAL, r#"<rect width="8" height="8"/>"#);
    let unused = parse_svg("Unused radial", unused.as_bytes()).unwrap();
    assert_eq!(unused, plain);
    assert!(unused.gradients.is_empty());
    assert_eq!(
        serde_json::to_vec(&unused).unwrap(),
        serde_json::to_vec(&plain).unwrap()
    );
}

#[test]
fn radial_profile_refuses_missing_nonconcentric_inherited_or_unsupported_even_unused_definitions() {
    for invalid in [
        RADIAL.replace(r#" gradientUnits="userSpaceOnUse""#, ""),
        RADIAL.replace("userSpaceOnUse", "objectBoundingBox"),
        RADIAL.replace(r#" cx="8px""#, ""),
        RADIAL.replace(r#" cy="8""#, ""),
        RADIAL.replace(r#" r="8px""#, ""),
        RADIAL.replace(r#"r="8px""#, r#"r="0""#),
        RADIAL.replace(r#"r="8px""#, r#"r="-1""#),
        RADIAL.replace(r#"cx="8px""#, r#"cx="50%""#),
        RADIAL.replace(r#"r="8px""#, r#"r="50%""#),
        RADIAL.replace(r#"cy="8""#, r#"cy="8cm""#),
        RADIAL.replace(r#"id="r""#, r#"id="r" fx="8.001""#),
        RADIAL.replace(r#"id="r""#, r#"id="r" fy="14.001""#),
        RADIAL.replace(r#"id="r""#, r#"id="r" fr=".01""#),
        RADIAL.replace(r#"id="r""#, r#"id="r" fr="0%""#),
        RADIAL.replace(r#"id="r""#, r#"id="r" gradientTransform="translate(1)""#),
        RADIAL.replace(r#"id="r""#, r##"id="r" href="#other""##),
        RADIAL.replace(r#"id="r""#, r#"id="r" href="other.svg#other""#),
        RADIAL.replace(r#"id="r""#, r#"id="r" style="spreadMethod:repeat""#),
        RADIAL.replace(r#"id="r""#, r#"id="r" spreadMethod="mirror""#),
        RADIAL.replace(r#"id="r""#, r#"id="r" x1="0""#),
        RADIAL.replace(r#"<stop offset="100%" stop-color="blue"/>"#, ""),
        format!("<g>{RADIAL}</g>"),
    ] {
        let svg = source(&invalid, r#"<rect width="8" height="8"/>"#);
        assert!(
            parse_svg("Unsupported unused radial", svg.as_bytes()).is_err(),
            "{invalid}"
        );
    }
    let outside =
        format!(r#"<svg width="64" height="16">{RADIAL}<rect width="8" height="8"/></svg>"#);
    assert!(parse_svg("Radial outside defs", outside.as_bytes()).is_err());
    let foreign = RADIAL.replace(
        r#"<stop offset="0""#,
        r#"<stop xmlns="urn:foreign" offset="0""#,
    );
    assert!(
        parse_svg(
            "Foreign radial stop",
            source(&foreign, r#"<rect width="8" height="8"/>"#).as_bytes()
        )
        .is_err()
    );
}
