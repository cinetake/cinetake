//! Bounded focal-point import; geometry admission remains in the shared model.
use super::*;
use ct_model::svg::SvgGradientSpread;

const FOCAL: &str = r#"<radialGradient id="r" gradientUnits="userSpaceOnUse" cx="40" cy="32" r="32"><stop offset="0" stop-color="red"/><stop offset="1" stop-color="blue"/></radialGradient>"#;
const OLD_RADIAL: &str = r#"<radialGradient id="r" gradientUnits="userSpaceOnUse" cx="8px" cy="8" r="8px"><stop offset="0" stop-color="red"/><stop offset="100%" stop-color="blue"/></radialGradient>"#;

fn focal_source(attributes: &str, body: &str) -> String {
    let gradient = FOCAL.replace(r#"id="r""#, &format!(r#"id="r" {attributes}"#));
    format!(
        r#"<svg width="80" height="64"><defs>{gradient}<rect id="tile" width="32" height="64"/></defs>{body}</svg>"#
    )
}

#[test]
fn radial_focus_defaults_center_and_bounded_points_keep_independent_editable_paints() {
    for (attributes, focal, normalized, spread) in [
        ("", None, [0.0, 0.0], SvgGradientSpread::Pad),
        (
            r#"fx="40px" fy="32" fr="0px""#,
            None,
            [0.0, 0.0],
            SvgGradientSpread::Pad,
        ),
        (
            r#"fx="32px""#,
            Some([32.0, 32.0]),
            [-0.25, 0.0],
            SvgGradientSpread::Pad,
        ),
        (
            r#"fy="8px" spreadMethod="repeat""#,
            Some([40.0, 8.0]),
            [0.0, -0.75],
            SvgGradientSpread::Repeat,
        ),
        (
            r#"fx="52" fy="48" spreadMethod="reflect""#,
            Some([52.0, 48.0]),
            [0.375, 0.5],
            SvgGradientSpread::Reflect,
        ),
        (
            r#"fx="64""#,
            Some([64.0, 32.0]),
            [0.75, 0.0],
            SvgGradientSpread::Pad,
        ),
    ] {
        let svg = focal_source(
            attributes,
            r##"<use href="#tile" fill="url(#r)" stroke="url(#r)" stroke-width="1"/><use href="#tile" x="32" fill="url(#r)"/>"##,
        );
        let bytes = svg.as_bytes().to_vec();
        let artwork = parse_svg("Focal paints", &bytes).unwrap();
        assert_eq!(bytes, svg.as_bytes());
        assert_eq!(artwork.shapes.len(), 2);
        assert_eq!(artwork.gradients.len(), 3);
        for gradient in &artwork.gradients {
            let radial = gradient.as_radial().unwrap();
            assert_eq!(radial.center, [40.0, 32.0]);
            assert_eq!(radial.radius, 32.0);
            assert_eq!(radial.focal, focal);
            assert_eq!(radial.normalized_focal(), Some(normalized));
            assert_eq!(radial.spread, spread);
            radial.validate().unwrap();
            let json = serde_json::to_value(radial).unwrap();
            if let Some(focal) = focal {
                assert_eq!(json["focal"], serde_json::json!(focal));
            } else {
                assert!(json.get("focal").is_none());
            }
        }
        assert_eq!(artwork.shapes[0].fill.unwrap().paint.gradient, Some(0));
        assert_eq!(artwork.shapes[0].stroke.unwrap().paint.gradient, Some(1));
        assert_eq!(artwork.shapes[1].fill.unwrap().paint.gradient, Some(2));
        let mut edited = artwork.clone();
        edited.gradients[0].stops_mut()[0].override_color = Some([1, 2, 3, 255]);
        edited.validate().unwrap();
        assert_ne!(edited.gradients[0], artwork.gradients[0]);
        assert_eq!(edited.gradients[1..], artwork.gradients[1..]);
    }

    // This exact formerly refused definition now falls inside the explicit
    // focal profile. Its original unused input still adds no embedded state.
    let radial = OLD_RADIAL.replace(r#"id="r""#, r#"id="r" fy="9""#);
    let unused = source(&radial, r#"<rect width="8" height="8"/>"#);
    let plain = source("", r#"<rect width="8" height="8"/>"#);
    assert_eq!(
        parse_svg("Former unused focal", unused.as_bytes()).unwrap(),
        parse_svg("Former unused focal", plain.as_bytes()).unwrap()
    );
    let used = source(&radial, r##"<rect width="8" height="8" fill="url(#r)"/>"##);
    let artwork = parse_svg("Former focal", used.as_bytes()).unwrap();
    let imported = artwork.gradients[0].as_radial().unwrap();
    assert_eq!(imported.focal, Some([8.0, 9.0]));
    assert!(imported.normalized_focal().is_some());
}

#[test]
fn radial_focus_refuses_farther_nonfinite_and_unsupported_points_even_when_unused() {
    for attributes in [
        // A nonzero focus below the shared shader center-branch threshold
        // refuses instead of silently rendering as concentric.
        r#"fx="40.0001""#,
        r#"fx="64.000000001""#,
        r#"fx="15.999999999""#,
        r#"fy="56.000000001""#,
        r#"fx="64" fy="56""#,
        r#"fx="72""#,
        r#"fy="65""#,
        r#"fx="NaN""#,
        r#"fy="inf""#,
        r#"fx="1e309""#,
        r#"fx="25%""#,
        r#"fy="32cm""#,
        r#"fx="32" fr=".01""#,
    ] {
        for body in [
            r#"<rect width="8" height="8"/>"#,
            r##"<rect width="8" height="8" fill="url(#r)"/>"##,
        ] {
            let svg = focal_source(attributes, body);
            assert!(
                parse_svg("Invalid focal", svg.as_bytes()).is_err(),
                "{attributes}; {body}"
            );
        }
    }

    // Original center=8/r=8/fx=8.001 has normalized distance 0.000125.
    // It remains refused: the shared shader admission requires >1/4096.
    let radial = OLD_RADIAL.replace(r#"id="r""#, r#"id="r" fx="8.001""#);
    for body in [
        r#"<rect width="8" height="8"/>"#,
        r##"<rect width="8" height="8" fill="url(#r)"/>"##,
    ] {
        let svg = source(&radial, body);
        assert!(parse_svg("Tiny focal", svg.as_bytes()).is_err());
    }
}
