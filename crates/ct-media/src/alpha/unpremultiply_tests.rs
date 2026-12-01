use super::*;

#[test]
fn every_legal_premultiplied_byte_survives_straight_storage() {
    let mut checked = 0;
    for alpha in 0_u16..=255 {
        for component in 0..=alpha {
            let mut pixel = [component as u8; 4];
            pixel[3] = alpha as u8;
            let before = pixel;
            unpremultiply(&mut pixel);
            assert_eq!(pixel[3], before[3]);
            premultiply(&mut pixel);
            assert_eq!(pixel, before, "component {component}, alpha {alpha}");
            checked += 1;
        }
    }
    assert_eq!(checked, 32_896);
}

#[test]
fn straight_storage_has_literal_low_alpha_and_canonical_zero_values() {
    let mut pixels = [
        100, 50, 25, 128, 60, 20, 8, 64, 1, 0, 1, 1, 255, 128, 64, 255, 20, 30, 40, 0,
    ];
    unpremultiply(&mut pixels);
    assert_eq!(
        pixels,
        [
            199, 100, 50, 128, 239, 80, 32, 64, 255, 0, 255, 1, 255, 128, 64, 255, 0, 0, 0, 0,
        ]
    );
}
