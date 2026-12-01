use super::*;

#[test]
fn dash_styles_inherit_independently_normalize_odd_lists_and_refuse_unsupported_values() {
    let artwork = parse_svg("Dashes", br#"<svg width="64" height="32" fill="none" stroke="red" stroke-dashoffset="-2"><g stroke-dasharray="none"><path d="M4 8H60" style="stroke-dasharray:4px,2,1;stroke-dashoffset:inherit"/><path d="M4 16H60" stroke-dasharray="4 2" style="stroke-dashoffset:2;stroke-dasharray:none"/></g></svg>"#).unwrap();
    let first = artwork.shapes[0].stroke.unwrap().dash.unwrap();
    assert_eq!(first.lengths(), &[4.0, 2.0, 1.0]);
    assert_eq!(first.offset(), 12.0);
    assert_eq!(first.normalized_count(), 6);
    assert!(artwork.shapes[1].stroke.unwrap().dash.is_none());
    for style in [
        "stroke-dasharray:-1 2",
        "stroke-dasharray:0 0",
        "stroke-dasharray:1% 2",
        "stroke-dasharray:var(--x)",
        "stroke-dasharray:NaN 2",
        "stroke-dashoffset:10%",
        "stroke-dashoffset:1000001",
        "stroke-dasharray:1,,2",
    ] {
        let source = format!(
            r#"<svg width="64" height="32"><defs><g style="{style}"/></defs><path d="M4 8H60" stroke="red"/></svg>"#
        );
        assert!(
            parse_svg("Invalid dash", source.as_bytes()).is_err(),
            "{style}"
        );
    }
    assert!(parse_svg("Unsupported pathLength", br#"<svg width="64" height="32"><path d="M4 8H60" stroke="red" stroke-dasharray="4 2" pathLength="10"/></svg>"#).is_err());
    assert!(parse_svg("Unsupported square zero-on dash", br#"<svg width="64" height="32"><path d="M4 8H60" stroke="red" stroke-dasharray="0 8" stroke-linecap="square"/></svg>"#).unwrap_err().contains("square"));
}
