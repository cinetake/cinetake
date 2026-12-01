//! Pure controls construct rectangles independently of the validator's pixel loop.

use super::*;

fn paint_rect(bytes: &mut [u8], rect: [usize; 4], rgba: [u8; 4]) {
    let [left, top, right, bottom] = rect;
    for row in bytes
        .as_chunks_mut::<{ 320 * 4 }>()
        .0
        .iter_mut()
        .take(bottom)
        .skip(top)
    {
        for pixel in row[left * 4..right * 4].as_chunks_mut::<4>().0 {
            *pixel = rgba;
        }
    }
}

fn pattern(id: u8) -> Vec<u8> {
    assert!(id < 4);
    let mut rgba = vec![0; 320 * 240 * 4];
    for (rect, color) in [
        ([0, 16, 160, 128], [255, 0, 0, 255]),
        ([160, 16, 320, 128], [0, 255, 0, 255]),
        ([0, 128, 160, 240], [0, 0, 255, 255]),
        ([160, 128, 320, 240], [255, 255, 0, 255]),
    ] {
        paint_rect(&mut rgba, rect, color);
    }
    for bit in 0..2 {
        let gray = if id & (1 << bit) == 0 { 0 } else { 255 };
        paint_rect(
            &mut rgba,
            [bit * 160, 0, (bit + 1) * 160, 16],
            [gray, gray, gray, 255],
        );
    }
    rgba
}

fn bgra(mut rgba: Vec<u8>) -> Vec<u8> {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    rgba
}

#[test]
fn recognizes_all_four_full_patterns_in_both_channel_orders() {
    for id in 0..4 {
        let rgba = pattern(id);
        assert_eq!(validate_rgba([320, 240], &rgba), Ok(id));
        assert_eq!(validate_bgra([320, 240], &bgra(rgba)), Ok(id));
    }
}

#[test]
fn known_id_samples_do_not_license_a_foreign_pixel_elsewhere() {
    for location in [
        0,
        1,
        159,
        160,
        319,
        15 * 320 + 319,
        16 * 320,
        128 * 320,
        320 * 240 - 1,
    ] {
        for channel in 0..4 {
            let mut bytes = bgra(pattern(3));
            assert_eq!(validate_bgra(SIZE, &bytes), Ok(3));
            bytes[location * 4 + channel] ^= 1;
            assert!(
                validate_bgra(SIZE, &bytes).is_err(),
                "pixel {location}, channel {channel}"
            );
        }
    }
}

#[test]
fn orientation_channel_order_and_opaque_alpha_are_not_ignored() {
    let original = pattern(1);
    assert_eq!(validate_rgba(SIZE, &original), Ok(1));
    assert!(validate_bgra(SIZE, &original).is_err());
    let mut flipped = Vec::with_capacity(original.len());
    for row in original.as_chunks::<{ 320 * 4 }>().0.iter().rev() {
        flipped.extend_from_slice(row);
    }
    assert!(validate_rgba(SIZE, &flipped).is_err());
    let mut transparent = original;
    transparent[4 * (200 * 320 + 200) + 3] = 0;
    assert!(validate_rgba(SIZE, &transparent).is_err());
}

#[test]
fn dimensions_and_exact_byte_length_are_checked_before_reading_pixels() {
    let bytes = pattern(0);
    for size in [[0, 0], [240, 320], [319, 240], [u32::MAX, u32::MAX]] {
        assert!(validate_rgba(size, &bytes).is_err());
    }
    for length in [0, 3, bytes.len() - 1] {
        assert!(validate_rgba(SIZE, &bytes[..length]).is_err());
    }
    let mut oversized = bytes;
    oversized.push(0);
    assert!(validate_rgba(SIZE, &oversized).is_err());
}

#[test]
fn foreign_occluder_and_partly_repainted_content_are_rejected() {
    let mut foreign = pattern(2);
    paint_rect(&mut foreign, [47, 31, 271, 209], [255, 0, 255, 255]);
    assert!(validate_rgba(SIZE, &foreign).is_err());
    // Matching the first ID-bar sample is insufficient: every bar pixel is checked.
    let mut torn_bar = pattern(0);
    paint_rect(&mut torn_bar, [1, 0, 160, 16], [255, 255, 255, 255]);
    assert!(validate_rgba(SIZE, &torn_bar).is_err());
}

#[test]
fn sequence_control_rejects_missing_repeated_reordered_and_shifted_pictures() {
    let ids = [0, 1, 2, 3];
    let times = [0, 250_000, 500_000, 750_000];
    assert_eq!(validate_sequence(&ids, &times), Ok(()));
    for wrong in [
        vec![0, 1, 2],
        vec![0, 1, 1, 3],
        vec![0, 2, 1, 3],
        vec![0, 1, 2, 3, 0],
    ] {
        assert!(validate_sequence(&wrong, &times).is_err());
    }
    for wrong in [
        vec![1, 250_001, 500_001, 750_001],
        vec![0, 250_000, 250_000, 750_000],
        vec![0, 250_000, 500_001, 750_000],
        vec![0, 250_000, 500_000],
    ] {
        assert!(validate_sequence(&ids, &wrong).is_err());
    }
}

#[test]
fn solid_cover_and_cover_with_authentic_id_bar_are_not_target_pictures() {
    // Magenta is symmetric under RGBA/BGRA, but every target body uses another
    // color. Copying the complete correct ID bar must not license that body.
    for id in 0..4 {
        let valid = pattern(id);
        let mut cover = vec![0; 320 * 240 * 4];
        paint_rect(&mut cover, [0, 0, 320, 240], [255, 0, 255, 255]);
        assert!(validate_rgba(SIZE, &cover).is_err());
        assert!(validate_bgra(SIZE, &cover).is_err());
        let bar_bytes = 320 * 16 * 4;
        cover[..bar_bytes].copy_from_slice(&valid[..bar_bytes]);
        assert!(validate_rgba(SIZE, &cover).is_err(), "authentic ID {id}");
        assert!(
            validate_bgra(SIZE, &bgra(cover)).is_err(),
            "authentic ID {id}"
        );
    }
}
