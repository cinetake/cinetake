use super::super::*;

#[test]
fn root_absolute_units_normalize_to_exact_pixels_with_existing_aspect_and_bytes() {
    for (width, height, pixels) in [
        ("1in", ".5in", [96, 48]),
        ("2.54cm", "12.7mm", [96, 48]),
        ("72pt", "3pc", [96, 48]),
        ("25.4mm", "36pt", [96, 48]),
        ("1.27e0cm", "1.5pc", [48, 24]),
        ("+.03125in", ".79375mm", [3, 3]),
        (".15875cm", ".75pt", [6, 1]),
        (".0625pc", "512pc", [1, 8192]),
        ("6144pt", "8192px", [8192, 8192]),
        ("0002.540000e+0cm", "127e-1mm", [96, 48]),
    ] {
        let source = |width: &str, height: &str| {
            format!(
                r#"<svg width="{width}" height="{height}" viewBox="10 20 24 12" preserveAspectRatio="xMaxYMax slice"><rect x="10" y="20" width="24" height="12" fill="red"/></svg>"#
            )
        };
        let physical = parse_svg("Root units", source(width, height).as_bytes()).unwrap();
        let numeric = parse_svg(
            "Root units",
            source(&pixels[0].to_string(), &pixels[1].to_string()).as_bytes(),
        )
        .unwrap();
        assert_eq!(physical.viewport, pixels, "{width} {height}");
        assert_eq!(physical, numeric, "{width} {height}");
        assert_eq!(
            serde_json::to_vec(&physical).unwrap(),
            serde_json::to_vec(&numeric).unwrap(),
            "only normalized pixels persist"
        );
    }
    let no_view = parse_svg(
        "No viewBox",
        br#"<svg width="1in" height="3pc"><rect width="4" height="4"/></svg>"#,
    )
    .unwrap();
    assert_eq!(no_view.viewport, [96, 48]);
    assert_eq!(no_view.shapes[0].transform, IDENTITY);
    let fallback = parse_svg(
        "Existing fallback",
        br#"<svg width="1in" viewBox="0 0 10.5 12.5"><rect width="4" height="4"/></svg>"#,
    )
    .unwrap();
    assert_eq!(fallback.viewport, [96, 13]);
}

#[test]
fn fractional_or_unbounded_root_units_and_nonroot_physical_lengths_refuse() {
    for width in [
        "1mm",
        "1cm",
        "1pt",
        "0.3333333333333333in",
        "1.0000000000000000000000000000000000001in",
        "2.5400000000000000000000000000000000001cm",
        "0in",
        "-1in",
        "-0pc",
        "513pc",
        "1000001in",
        "1e300in",
        "1e-999999999999999mm",
        "1Q",
        "1em",
        "100%",
        "1IN",
        "1 in",
        "1.in",
        "calc(1in)",
        "NaNpt",
        "infpc",
    ] {
        let source =
            format!(r#"<svg width="{width}" height="10"><rect width="2" height="2"/></svg>"#);
        assert!(
            parse_svg("Refused root units", source.as_bytes()).is_err(),
            "{width}"
        );
    }
    for body in [
        r#"<rect width="2.54cm" height="2"/>"#,
        r#"<rect width="2" height="2" stroke="red" stroke-width=".75pt"/>"#,
        r#"<svg overflow="visible" width="1in" height="2"><rect width="2" height="2"/></svg>"#,
        r##"<defs><symbol id="tile" overflow="visible" width="1in" height="2"><rect width="2" height="2"/></symbol></defs><use href="#tile"/>"##,
        r##"<defs><symbol id="tile" overflow="visible" width="2" height="2"><rect width="2" height="2"/></symbol></defs><use href="#tile" width="1pc"/>"##,
    ] {
        let source = format!(r#"<svg width="1in" height="3pc">{body}</svg>"#);
        assert!(parse_svg("Root only", source.as_bytes()).is_err(), "{body}");
    }
}
