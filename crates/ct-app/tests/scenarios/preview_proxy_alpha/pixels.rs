use super::*;

pub(super) fn raw(rgba: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let offset = ((y * width + x) * 4) as usize;
    rgba[offset..offset + 4].try_into().unwrap()
}

pub(super) fn canvas(h: &mut Harness<'static, Option<EditorApp>>) {
    assert!(
        app(h).preview.is_none(),
        "the oracle measures the composition, not bin preview"
    );
    let rect = app(h).state.canvas.last_view;
    assert!(rect.width() > 1280.0 && rect.height() > 500.0);
    let image = h.render().expect("actual alpha composition GPU frame");
    // Literal source-over colors at uniform interiors. Thumbnail, toolbar,
    // timeline, selection handles and the high-frequency detail are excluded.
    for (x, y, expected) in [
        (200.0, 200.0, [16_u8, 32, 64, 255]),
        (800.0, 200.0, [72, 44, 58, 255]),
        (1600.0, 200.0, [56, 96, 144, 255]),
        (1600.0, 1200.0, [104, 48, 112, 255]),
        (2400.0, 200.0, [32, 224, 96, 255]),
    ] {
        let point = rect.min + egui::vec2(x / 2560.0 * rect.width(), y / 1440.0 * rect.height());
        let px = point.x.round() as u32;
        let py = point.y.round() as u32;
        let mut matches = 0;
        for sy in py - 3..=py + 3 {
            for sx in px - 3..=px + 3 {
                let actual = image.get_pixel(sx, sy).0;
                if actual
                    .into_iter()
                    .zip(expected)
                    .all(|(a, b)| a.abs_diff(b) <= 3)
                {
                    matches += 1;
                }
            }
        }
        assert_eq!(
            matches,
            49,
            "alpha canvas ({x},{y}) must show {expected:?}, got center {:?}",
            image.get_pixel(px, py).0
        );
    }
}
