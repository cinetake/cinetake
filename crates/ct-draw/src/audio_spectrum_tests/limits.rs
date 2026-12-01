use super::*;

#[test]
fn invalid_size_scale_reject_and_tiny_or_large_rasters_remain_bounded() {
    let mut annotation = annotation();
    let source = [[1.0; 32]; 2];
    for size in [
        [0.0, 20.0],
        [-1.0, 20.0],
        [f32::NAN, 20.0],
        [20.0, f32::INFINITY],
        [20.0, f32::NEG_INFINITY],
    ] {
        annotation.size = size;
        assert!(
            rasterize_with_audio_signals(&annotation, 1.0, Time::ZERO, None, None, Some(&source))
                .is_none()
        );
    }
    annotation.size = [320.0, 100.0];
    for scale in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(
            rasterize_with_audio_signals(&annotation, scale, Time::ZERO, None, None, Some(&source))
                .is_none()
        );
    }
    for (size, scale) in [
        ([0.1, 0.1], 1.0),
        ([16_384.0, 2.0], 2.0),
        ([320.0, 100.0], 0.001),
    ] {
        annotation.size = size;
        let raster = render(&annotation, &source, scale);
        assert!(raster.width > 0 && raster.height > 0);
        assert!(raster.width <= MAX_EDGE as u32 && raster.height <= MAX_EDGE as u32);
        assert!((raster.width as u64 * raster.height as u64) <= MAX_PIXELS as u64);
        assert!(
            raster
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[..3].iter().all(|value| *value <= pixel[3]))
        );
    }
}
