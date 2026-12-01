//! Bounded inline declarations normalize to existing stop state, with no CSS recovery.
use super::*;

const RADIAL: &str = r#"<radialGradient id="g" gradientUnits="userSpaceOnUse" cx="8" cy="8" r="8"><stop offset="0" stop-color="red"/><stop offset=".5" stop-color="lime" stop-opacity="1"/><stop offset="1" stop-color="blue"/></radialGradient>"#;
const PAINT: &str = r##"<rect width="16" height="16" fill="url(#g)"/>"##;

fn parsed(definition: &str) -> SvgArtwork {
    parse_svg("Stop style", source(definition, PAINT).as_bytes()).unwrap()
}

#[test]
fn stop_inline_style_precedence_defaults_bounds_and_all_values_keep_strict_profile() {
    for base in [GRADIENT, RADIAL] {
        let original = parsed(base);
        // Exact old stop-color:red fixture, now equivalent to its attribute.
        let color_style = base.replace(r#"stop-color="red""#, r#"style="stop-color:red""#);
        assert_eq!(parsed(&color_style), original);
        assert_eq!(
            serde_json::to_vec(&parsed(&color_style)).unwrap(),
            serde_json::to_vec(&original).unwrap()
        );
        // Exact old stop-opacity:.5 fixture, now admitted with the same f64 state.
        let opacity_style = base.replace(r#"stop-opacity="1""#, r#"style="stop-opacity:.5""#);
        let attribute_half = base.replace(r#"stop-opacity="1""#, r#"stop-opacity=".5""#);
        assert_eq!(parsed(&opacity_style), parsed(&attribute_half));
        let mut expected = original.clone();
        expected.gradients[0].stops_mut()[1].opacity = Some(0.5);
        let precedence = base.replace(r#"stop-color="lime" stop-opacity="1""#, r#"stop-color="red" stop-opacity=".25" style=" ; stop-color: blue; stop-opacity: .75; ; stop-color : #0f0 ; stop-opacity:.5; ""#);
        assert_eq!(
            parsed(&precedence),
            expected,
            "attributes precede inline, duplicate declarations apply left to right"
        );
        let one = base.replace(r#"stop-opacity="1""#, r#"style="stop-opacity:1;""#);
        assert_eq!(parsed(&one), original);
        let empty_style =
            base.replace(r#"stop-color="lime""#, r#"stop-color="lime" style=" ; ; ""#);
        assert_eq!(parsed(&empty_style), original);
        let sixteen = base.replace(
            r#"stop-color="lime""#,
            &format!(
                r#"stop-color="lime" style="{}""#,
                " ;stop-color:lime; ".repeat(16)
            ),
        );
        assert_eq!(
            parsed(&sixteen),
            original,
            "empty separators do not charge the16 declaration bound"
        );
        let seventeen = base.replace(
            r#"stop-color="lime""#,
            &format!(
                r#"stop-color="lime" style="{}""#,
                "stop-color:lime;".repeat(17)
            ),
        );
        assert!(
            parse_svg(
                "Too many stop declarations",
                source(&seventeen, PAINT).as_bytes()
            )
            .is_err()
        );
        for valid in [&color_style, &opacity_style] {
            let unused = source(valid, r#"<rect width="8" height="8"/>"#);
            let plain = source("", r#"<rect width="8" height="8"/>"#);
            assert_eq!(
                parse_svg("Unused stop style", unused.as_bytes()).unwrap(),
                parse_svg("Unused stop style", plain.as_bytes()).unwrap()
            );
        }
        for declaration in [
            "stop-color:red;fill:blue;stop-color:lime",
            "stop-opacity:2;stop-opacity:.5",
            "stop-color:rgba(0,255,0,.5);stop-color:lime",
            "stop-opacity:50%",
            "stop-color:currentColor",
            "offset:.5",
            "stop-color:red!important",
            "stop-color:var(--color)",
            "stop-color:red/*comment*/",
            r"stop-color:\72 ed",
            "Stop-color:red",
            "stop-color",
            "stop-color:",
            ":red",
        ] {
            let invalid = base.replace(
                r#"stop-color="lime""#,
                &format!(r#"stop-color="lime" style="{declaration}""#),
            );
            for body in [r#"<rect width="8" height="8"/>"#, PAINT] {
                assert!(
                    parse_svg(
                        "Invalid stop declarations",
                        source(&invalid, body).as_bytes()
                    )
                    .is_err(),
                    "{declaration}"
                );
            }
        }
        // Invalid supplied attributes cannot be hidden by valid inline winners.
        for attributes in [
            r#"stop-color="rgba(0,255,0,.5)" style="stop-color:lime""#,
            r#"stop-color="lime" stop-opacity="2" style="stop-opacity:.5""#,
        ] {
            let invalid = base.replace(r#"stop-color="lime" stop-opacity="1""#, attributes);
            assert!(
                parse_svg(
                    "Invalid overridden attribute",
                    source(&invalid, PAINT).as_bytes()
                )
                .is_err()
            );
        }
        let missing = base.replace(r#"stop-color="lime""#, r#"style="stop-opacity:.5""#);
        assert!(parse_svg("Missing stop color", source(&missing, PAINT).as_bytes()).is_err());
    }
}
