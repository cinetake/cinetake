use super::*;
use ct_model::svg::SvgGradientSpread;

#[test]
fn spread_profile_preserves_pad_and_admits_independent_repeat_reflect_instances() {
    // Exact former wrapped negative, archived before this contract expansion.
    let original = source(
        &GRADIENT.replace(r#"id="g""#, r#"id="g" spreadMethod="repeat""#),
        r#"<rect width="8" height="8"/>"#,
    );
    let unused = parse_svg("Unused invalid gradient", original.as_bytes()).unwrap();
    assert!(
        unused.gradients.is_empty(),
        "unused definitions add no saved spread state"
    );
    for (token, spread) in [
        (None, SvgGradientSpread::Pad),
        (Some("pad"), SvgGradientSpread::Pad),
        (Some(" pad "), SvgGradientSpread::Pad),
        (Some("repeat"), SvgGradientSpread::Repeat),
        (Some(" reflect "), SvgGradientSpread::Reflect),
    ] {
        let gradient = match token {
            Some(token) => {
                GRADIENT.replace(r#"id="g""#, &format!(r#"id="g" spreadMethod="{token}""#))
            }
            None => GRADIENT.to_owned(),
        };
        let definitions = format!(r#"{gradient}<rect id="tile" width="16" height="16"/>"#);
        let svg = source(
            &definitions,
            r##"<use href="#tile" fill="url(#g)" stroke="url(#g)" stroke-width="1"/><use href="#tile" x="32" fill="url(#g)"/>"##,
        );
        let artwork = parse_svg("Spread instances", svg.as_bytes()).unwrap();
        assert_eq!(artwork.gradients.len(), 3);
        assert!(
            artwork
                .gradients
                .iter()
                .all(|gradient| gradient.spread() == spread)
        );
        assert_eq!(artwork.shapes[0].fill.unwrap().paint.gradient, Some(0));
        assert_eq!(artwork.shapes[0].stroke.unwrap().paint.gradient, Some(1));
        assert_eq!(artwork.shapes[1].fill.unwrap().paint.gradient, Some(2));
        let json = serde_json::to_value(&artwork.gradients[0]).unwrap();
        match spread {
            SvgGradientSpread::Pad => {
                assert!(json.get("spread").is_none(), "old Pad bytes omit spread")
            }
            SvgGradientSpread::Reflect => assert_eq!(json["spread"], "reflect"),
            SvgGradientSpread::Repeat => assert_eq!(json["spread"], "repeat"),
        }
        let mut edited = artwork.clone();
        edited.gradients[0].stops_mut()[0].override_color = Some([1, 2, 3, 255]);
        edited.validate().unwrap();
        assert_eq!(edited.gradients[1], artwork.gradients[1]);
        assert_eq!(edited.gradients[2], artwork.gradients[2]);
    }
    for token in [
        "",
        "mirror",
        "Pad",
        "repeat reflect",
        "pad,repeat",
        "inherit",
        "calc(1)",
    ] {
        let svg = source(
            &GRADIENT.replace(r#"id="g""#, &format!(r#"id="g" spreadMethod="{token}""#)),
            r#"<rect width="8" height="8"/>"#,
        );
        assert!(
            parse_svg("Unsupported spread", svg.as_bytes()).is_err(),
            "{token}"
        );
    }
}

#[test]
fn imported_repeat_and_reflect_fill_and_stroke_use_literal_negative_positive_periods() {
    for (mode, expected) in [
        ("repeat", [0_u8, 64, 64, 191, 64, 64, 191, 64, 191]),
        ("reflect", [0_u8, 64, 191, 64, 64, 191, 64, 191, 64]),
    ] {
        let svg = format!(
            r##"<svg width="48" height="12"><defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x1="16.5" y1="0" x2="24.5" y2="0" spreadMethod="{mode}"><stop offset="0" stop-color="black"/><stop offset="1" stop-color="white"/></linearGradient></defs><path d="M0 2H48" fill="none" stroke="url(#g)" stroke-width="4"/><rect y="6" width="48" height="6" fill="url(#g)"/></svg>"##
        );
        let artwork = parse_svg("Spread pixels", svg.as_bytes()).unwrap();
        let raster = crate::svg::rasterize(&artwork, [48, 12]).unwrap();
        // At pixel centers, t=(x-16)/8. These fixed probes include periods
        // [-2,-1),[-1,0),[0,1),[1,2),[3,4), without deriving truth from the shader.
        for (x, value) in [0, 2, 10, 14, 18, 26, 30, 42, 46].into_iter().zip(expected) {
            for y in [2, 9] {
                let pixel = raster.pixel(x, y);
                assert!(
                    pixel[..3].iter().all(|byte| byte.abs_diff(value) <= 1),
                    "{mode} ({x},{y}): {pixel:?}"
                );
                assert_eq!(pixel[3], 255);
            }
        }
    }
}
