//! Numeric stop opacity is independent of editable opaque RGB and uniform paint.
use super::*;

const RADIAL: &str = r#"<radialGradient id="g" gradientUnits="userSpaceOnUse" cx="8" cy="8" r="8"><stop offset="0" stop-color="red"/><stop offset=".5" stop-color="lime" stop-opacity="1"/><stop offset="1" stop-color="blue"/></radialGradient>"#;
const INSTANCES: &str = r##"<use href="#tile" fill="url(#g)" stroke="url(#g)" stroke-width="1" stroke-opacity=".25"/><use href="#tile" x="32" fill="url(#g)" fill-opacity=".5"/>"##;

#[test]
fn numeric_stop_opacity_normalizes_one_preserves_rgb_instances_and_refuses_invalid_unused() {
    for base in [GRADIENT, RADIAL] {
        let absent = base.replace(r#" stop-opacity="1""#, "");
        let absent = source(
            &format!(r#"{absent}<rect id="tile" width="16" height="16"/>"#),
            INSTANCES,
        );
        let absent = parse_svg("Stop opacity", absent.as_bytes()).unwrap();
        for (token, opacity) in [
            ("1", None),
            ("1.0", None),
            (".5", Some(0.5)),
            ("0", Some(0.0)),
            (".9999", Some(0.9999)),
        ] {
            let gradient =
                base.replace(r#"stop-opacity="1""#, &format!(r#"stop-opacity="{token}""#));
            let svg = source(
                &format!(r#"{gradient}<rect id="tile" width="16" height="16"/>"#),
                INSTANCES,
            );
            let bytes = svg.as_bytes().to_vec();
            let artwork = parse_svg("Stop opacity", &bytes).unwrap();
            assert_eq!(bytes, svg.as_bytes());
            assert_eq!(artwork.shapes.len(), 2);
            assert_eq!(artwork.gradients.len(), 3);
            assert_eq!(artwork.shapes[0].fill.unwrap().paint.gradient, Some(0));
            assert_eq!(artwork.shapes[0].stroke.unwrap().paint.gradient, Some(1));
            assert_eq!(artwork.shapes[1].fill.unwrap().paint.gradient, Some(2));
            assert_eq!(artwork.shapes[0].fill.unwrap().paint.opacity, 1.0);
            assert_eq!(artwork.shapes[0].stroke.unwrap().paint.opacity, 0.25);
            assert_eq!(artwork.shapes[1].fill.unwrap().paint.opacity, 0.5);
            for gradient in &artwork.gradients {
                let stops = gradient.stops();
                assert_eq!(stops[0].opacity, None);
                assert_eq!(stops[1].opacity, opacity);
                assert_eq!(stops[2].opacity, None);
                assert_eq!(stops[1].original, [0, 255, 0, 255]);
                assert_eq!(stops[1].color(), [0, 255, 0, 255]);
                assert_eq!(stops[1].override_color, None);
            }
            if opacity.is_none() {
                assert_eq!(artwork, absent);
                assert_eq!(
                    serde_json::to_vec(&artwork).unwrap(),
                    serde_json::to_vec(&absent).unwrap()
                );
            }
            let mut edited = artwork.clone();
            edited.gradients[0].stops_mut()[1].override_color = Some([1, 2, 3, 255]);
            edited.validate().unwrap();
            assert_eq!(edited.gradients[0].stops()[1].color(), [1, 2, 3, 255]);
            assert_eq!(edited.gradients[0].stops()[1].opacity, opacity);
            assert_eq!(edited.gradients[1..], artwork.gradients[1..]);
            edited.gradients[0].stops_mut()[1].override_color = None;
            assert_eq!(edited, artwork, "RGB Reset retains authored stop opacity");
        }
        let half = base.replace(r#"stop-opacity="1""#, r#"stop-opacity=".5""#);
        let unused = source(&half, r#"<rect width="8" height="8"/>"#);
        let plain = source("", r#"<rect width="8" height="8"/>"#);
        assert_eq!(
            parse_svg("Unused half opacity", unused.as_bytes()).unwrap(),
            parse_svg("Unused half opacity", plain.as_bytes()).unwrap()
        );
        for token in ["2", "-.01", "NaN", "inf", "50%", "calc(.5)", "inherit"] {
            let gradient =
                base.replace(r#"stop-opacity="1""#, &format!(r#"stop-opacity="{token}""#));
            for body in [
                r#"<rect width="8" height="8"/>"#,
                r##"<rect width="8" height="8" fill="url(#g)"/>"##,
            ] {
                assert!(
                    parse_svg("Invalid stop opacity", source(&gradient, body).as_bytes()).is_err(),
                    "{token}"
                );
            }
        }
        let styled = base.replace(r#"stop-opacity="1""#, r#"style="stop-opacity:inherit""#);
        assert!(
            parse_svg(
                "Unsupported stop style",
                source(&styled, r#"<rect width="8" height="8"/>"#).as_bytes()
            )
            .is_err()
        );
    }
}
