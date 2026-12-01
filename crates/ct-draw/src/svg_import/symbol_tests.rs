use super::*;

fn parse(body: &str) -> Result<SvgArtwork> {
    parse_svg(
        "Visible symbol fixture",
        format!(r#"<svg width="100" height="100">{body}</svg>"#).as_bytes(),
    )
}

#[test]
fn symbol_instances_use_their_own_viewports_and_inherit_independent_paints() {
    let artwork = parse_svg("Symbol instances", br##"<svg width="200" height="100" viewBox="0 0 100 100">
      <g fill="green" transform="translate(90 90)"><defs>
        <symbol id="tile" overflow="visible" width="40" height="20" viewBox="10 20 10 10" transform="translate(1 2)">
          <rect x="10" y="20" width="10" height="10"/>
        </symbol>
      </defs></g>
      <use href="#tile" x="3" y="4" transform="scale(2)" fill="red"/>
      <use href="#tile" x="60" y="10" width="20" height="40" fill="blue"/>
    </svg>"##).unwrap();
    assert_eq!(artwork.shapes.len(), 2);
    // Root meet: +50x. Use transform precedes x/y, then symbol transform,
    // then its own meet transform, independent of the definition ancestors.
    assert_eq!(
        artwork.shapes[0].transform,
        [4.0, 0.0, 0.0, 4.0, 38.0, -68.0]
    );
    assert_eq!(
        artwork.shapes[1].transform,
        [2.0, 0.0, 0.0, 2.0, 91.0, -18.0]
    );
    assert_eq!(artwork.shapes[0].path[0], SvgCommand::Move([10.0, 20.0]));
    assert_eq!(
        artwork.shapes[0].fill.unwrap().paint.original,
        [255, 0, 0, 255]
    );
    assert_eq!(
        artwork.shapes[1].fill.unwrap().paint.original,
        [0, 0, 255, 255]
    );
    let mut edited = artwork.clone();
    edited.shapes[0].fill.as_mut().unwrap().paint.override_color = Some([1, 2, 3, 255]);
    assert_eq!(edited.shapes[1], artwork.shapes[1]);
}

#[test]
fn symbol_aspect_policies_and_fractional_dimensions_preserve_literal_matrices() {
    for (policy, width, height, expected) in [
        ("xMaxYMin meet", "30", "10", [1.0, 0.0, 0.0, 1.0, 24.0, 5.0]),
        (
            "xMinYMax slice",
            "30",
            "10",
            [3.0, 0.0, 0.0, 3.0, 4.0, -15.0],
        ),
        ("none", "30", "10", [3.0, 0.0, 0.0, 1.0, 4.0, 5.0]),
        ("none", "2.5", "1.25", [0.25, 0.0, 0.0, 0.125, 4.0, 5.0]),
    ] {
        let source = format!(
            r##"<symbol id="s" overflow="visible" width="{width}" height="{height}" viewBox="0 0 10 10" preserveAspectRatio="{policy}"><rect width="10" height="10"/></symbol><use href="#s" x="4" y="5"/>"##
        );
        let artwork = parse(&source).unwrap();
        assert_eq!(
            artwork.shapes[0].transform, expected,
            "{policy}, {width}x{height}"
        );
    }
    let no_view = parse(r##"<symbol id="s" overflow="visible"><rect width="10" height="10"/></symbol><use href="#s" width="30" height="10" x="4" y="5"/>"##).unwrap();
    assert_eq!(no_view.shapes[0].transform, [1.0, 0.0, 0.0, 1.0, 4.0, 5.0]);
    let one_override = parse(r##"<symbol id="s" overflow="visible" width="40" height="20" viewBox="0 0 10 10"><rect width="10" height="10"/></symbol><use href="#s" width="20"/>"##).unwrap();
    assert_eq!(
        one_override.shapes[0].transform,
        [2.0, 0.0, 0.0, 2.0, 0.0, 0.0]
    );
}

#[test]
fn only_direct_symbol_use_targets_render_not_nested_definitions() {
    let artwork = parse(r##"<symbol id="outer" overflow="visible" width="10" height="10">
      <rect width="10" height="10" fill="red"/>
      <symbol id="inner" overflow="visible" width="10" height="10"><rect width="10" height="10" fill="blue"/></symbol>
    </symbol><use href="#outer"/><use href="#inner" x="20"/><rect x="40" width="10" height="10" fill="green"/>"##).unwrap();
    assert_eq!(artwork.shapes.len(), 3);
    assert_eq!(
        artwork.shapes[0].fill.unwrap().paint.original,
        [255, 0, 0, 255]
    );
    assert_eq!(
        artwork.shapes[1].fill.unwrap().paint.original,
        [0, 0, 255, 255]
    );
    assert_eq!(artwork.shapes[1].transform, [1.0, 0.0, 0.0, 1.0, 20.0, 0.0]);
    assert_eq!(
        artwork.shapes[2].fill.unwrap().paint.original,
        [0, 128, 0, 255]
    );
}

#[test]
fn unsupported_symbol_clipping_sizing_and_attributes_refuse_even_when_unused() {
    for attributes in [
        "",
        "overflow=\"hidden\"",
        "overflow=\"auto\"",
        "overflow=\"inherit\"",
        "style=\"overflow:visible\"",
        "overflow=\"visible\" style=\"overflow:hidden\"",
        "overflow=\"visible\" refX=\"0\"",
        "overflow=\"visible\" x=\"2\"",
        "overflow=\"visible\" width=\"10%\"",
        "overflow=\"visible\" width=\"auto\"",
        "overflow=\"visible\" width=\"0\"",
        "overflow=\"visible\" height=\"-1\"",
        "overflow=\"visible\" height=\"8193\"",
        "overflow=\"visible\" viewBox=\"0 0 0 10\"",
        "overflow=\"visible\" preserveAspectRatio=\"xMidYMid stretch\"",
    ] {
        let body = format!(
            r#"<defs><symbol id="unused" {attributes}><rect width="1" height="1"/></symbol></defs><rect width="1" height="1"/>"#
        );
        assert!(parse(&body).is_err(), "{attributes}");
    }
    for instance in [
        r##"<use href="#s"/>"##,
        r##"<use href="#s" width="10"/>"##,
        r##"<use href="#s" width="10%" height="10"/>"##,
        r##"<use href="#s" width="auto" height="10"/>"##,
        r##"<use href="#s" width="0" height="10"/>"##,
        r##"<use href="#s" width="1" height="10" preserveAspectRatio="none"/>"##,
    ] {
        let body = format!(
            r#"<symbol id="s" overflow="visible"><rect width="1" height="1"/></symbol><defs>{instance}</defs><rect width="1" height="1"/>"#
        );
        assert!(parse(&body).is_err(), "{instance}");
    }
    let error = parse(r##"<symbol id="s" width="1" height="1"><rect width="1" height="1"/></symbol><use href="#s"/>"##).unwrap_err();
    assert!(error.contains("symbol viewport clipping is unsupported"));
}

#[test]
fn symbols_share_existing_cycle_shape_and_numeric_expansion_bounds() {
    let definitions = r#"<symbol id="s" overflow="visible" width="1" height="1"><rect width="1" height="1"/></symbol>"#;
    let uses = r##"<use href="#s"/>"##;
    assert_eq!(
        parse(&format!("{definitions}{}", uses.repeat(512)))
            .unwrap()
            .shapes
            .len(),
        512
    );
    assert!(
        parse(&format!("{definitions}{}", uses.repeat(513)))
            .unwrap_err()
            .contains("512 painted shapes")
    );
    assert!(parse(r##"<symbol id="s" overflow="visible" width="1" height="1"><use href="#s"/></symbol><use href="#s"/>"##).unwrap_err().contains("Cyclic SVG use"));
    assert!(parse(r##"<symbol id="s" overflow="visible" width="8192" height="1" viewBox="0 0 0.000000001 1" preserveAspectRatio="none"><rect width="1" height="1"/></symbol><use href="#s"/>"##).unwrap_err().contains("bounds"));
    assert!(parse(r##"<symbol id="s" overflow="visible" width="1" height="1"><svg width="1" height="1"><rect width="1" height="1"/></svg></symbol><use href="#s"/>"##).is_err());
}
