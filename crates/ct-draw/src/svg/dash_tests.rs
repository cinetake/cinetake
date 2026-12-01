use super::*;

#[test]
fn shared_raster_obeys_signed_offset_subpath_reset_and_transformed_dash_distances() {
    let artwork = crate::svg_import::parse_svg("Dash raster", br#"<svg width="64" height="40" fill="none" stroke="red" stroke-width="2"><path d="M4 6H28 M4 12H28" stroke-dasharray="4 4"/><path d="M4 18H28" stroke-dasharray="4 4" stroke-dashoffset="2"/><path d="M4 24H28" stroke-dasharray="4 4" stroke-dashoffset="-2"/><path d="M2 16H14" stroke-dasharray="2 2" transform="scale(2)"/></svg>"#).unwrap();
    let raster = rasterize(&artwork, [64, 40]).unwrap();
    for (x, y, on) in [
        (5, 6, true),
        (9, 6, false),
        (13, 6, true),
        (5, 12, true),
        (9, 12, false),
        (5, 18, true),
        (7, 18, false),
        (11, 18, true),
        (5, 24, false),
        (7, 24, true),
        (11, 24, false),
        (5, 32, true),
        (9, 32, false),
        (13, 32, true),
    ] {
        let at = (y * 64 + x) * 4;
        assert_eq!(
            &raster.rgba[at..at + 4],
            &if on { [255, 0, 0, 255] } else { [0; 4] },
            "dash pixel ({x},{y})"
        );
    }
    let doubled = rasterize(&artwork, [128, 80]).unwrap();
    for (x, y, on) in [
        (10, 12, true),
        (18, 12, false),
        (26, 12, true),
        (14, 48, true),
        (22, 48, false),
    ] {
        let at = (y * 128 + x) * 4;
        assert_eq!(
            &doubled.rgba[at..at + 4],
            &if on { [255, 0, 0, 255] } else { [0; 4] }
        );
    }
    let mut curve = artwork.clone();
    curve.shapes[0].path = vec![
        SvgCommand::Move([4.0, 6.0]),
        SvgCommand::Quad([16.0, 6.0], [28.0, 6.0]),
        SvgCommand::Move([4.0, 12.0]),
        SvgCommand::Line([28.0, 12.0]),
    ];
    let curved = rasterize(&curve, [64, 40]).unwrap();
    for (x, y) in [(5, 6), (9, 6), (13, 6), (5, 12), (9, 12)] {
        let at = (y * 64 + x) * 4;
        assert_eq!(
            &curved.rgba[at..at + 4],
            &raster.rgba[at..at + 4],
            "collinear quadratic dash witness"
        );
    }
    let dots = crate::svg_import::parse_svg("Zero dash with round caps", br#"<svg width="64" height="40"><path d="M4 36H60" fill="none" stroke="red" stroke-width="4" stroke-linecap="round" stroke-dasharray="0 8"/></svg>"#).unwrap();
    let dots = rasterize(&dots, [64, 40]).unwrap();
    for (x, on) in [(4, true), (8, false), (12, true)] {
        let at = (36 * 64 + x) * 4;
        assert_eq!(
            &dots.rgba[at..at + 4],
            &if on { [255, 0, 0, 255] } else { [0; 4] }
        );
    }
}
