use super::*;
use ct_model::{Annotation, Time};

const COLOR: [u8; 4] = [240, 40, 80, 255];

fn annotation() -> Annotation {
    let mut annotation = Annotation::audio_waveform();
    annotation.size = [400.0, 80.0];
    annotation.style.fill = Some(COLOR);
    annotation
}

fn dc(left: f32, right: f32) -> WaveformWindow {
    [WaveformBucket {
        min: [left, right],
        max: [left, right],
    }; WAVEFORM_BUCKETS]
}

fn render(annotation: &Annotation, window: &WaveformWindow, scale: f32) -> Raster {
    rasterize_at_with_audio(annotation, scale, Time::ZERO, None, Some(window)).unwrap()
}

fn pixel(raster: &Raster, scale: f32, x: f32, y: f32) -> [u8; 4] {
    raster.pixel(
        ((x + raster.margin) * scale) as u32,
        ((y + raster.margin) * scale) as u32,
    )
}

fn centroid(raster: &Raster, scale: f32, channel: usize) -> f32 {
    let (from, to) = if channel == 0 { (0, 36) } else { (44, 80) };
    let (mut weighted, mut mass) = (0.0, 0.0);
    for y in (from as f32 * scale) as u32..(to as f32 * scale) as u32 {
        let logical_y = (y as f32 + 0.5) / scale;
        let alpha = pixel(raster, scale, 200.0, logical_y)[3] as f32;
        weighted += logical_y * alpha;
        mass += alpha;
    }
    assert!(mass > 0.0, "channel {channel} has no visible trace");
    weighted / mass
}

#[test]
fn signed_dc_and_silence_have_thin_traces_at_distinct_linear_heights() {
    let annotation = annotation();
    for scale in [1.0, 2.0] {
        let positive = render(&annotation, &dc(0.5, -0.5), scale);
        let reversed = render(&annotation, &dc(-0.5, 0.5), scale);
        let silence = render(&annotation, &dc(0.0, 0.0), scale);
        for (raster, expected) in [
            (&positive, [9.0, 71.0]),
            (&reversed, [27.0, 53.0]),
            (&silence, [18.0, 62.0]),
        ] {
            for (channel, value) in expected.into_iter().enumerate() {
                assert!((centroid(raster, scale, channel) - value).abs() < 0.6);
            }
            assert_eq!(pixel(raster, scale, 200.0, 40.0)[3], 0, "empty stereo gap");
            assert_eq!(raster.pixel(0, 0)[3], 0, "transparent raster margin");
        }
        assert!(
            positive.rgba != reversed.rgba,
            "equal absolute peaks do not imply equal signed envelopes"
        );
        assert!(positive.rgba != silence.rgba);
    }
}

#[test]
fn asymmetric_ranges_and_earliest_latest_buckets_keep_their_geometry() {
    let annotation = annotation();
    let range = [WaveformBucket {
        min: [-0.25, -0.75],
        max: [0.75, 0.25],
    }; WAVEFORM_BUCKETS];
    let raster = render(&annotation, &range, 1.0);
    assert_eq!(pixel(&raster, 1.0, 200.0, 12.0), COLOR);
    assert_eq!(pixel(&raster, 1.0, 200.0, 65.0), COLOR);
    assert_eq!(pixel(&raster, 1.0, 200.0, 2.0)[3], 0);
    assert_eq!(pixel(&raster, 1.0, 200.0, 50.0)[3], 0);
    let mut history = dc(0.0, 0.0);
    history[0] = WaveformBucket {
        min: [1.0, -1.0],
        max: [1.0, -1.0],
    };
    history[99] = WaveformBucket {
        min: [-1.0, 1.0],
        max: [-1.0, 1.0],
    };
    let raster = render(&annotation, &history, 1.0);
    assert_eq!(pixel(&raster, 1.0, 1.0, 0.0), COLOR);
    assert_eq!(pixel(&raster, 1.0, 397.0, 35.0), COLOR);
    assert_eq!(pixel(&raster, 1.0, 1.0, 79.0), COLOR);
    assert_eq!(pixel(&raster, 1.0, 397.0, 44.0), COLOR);
    history[0] = history[99];
    let changed = render(&annotation, &history, 1.0);
    assert!(
        raster.rgba != changed.rgba,
        "oldest history matters even when newest bucket is unchanged"
    );
}

#[test]
fn shorter_windows_place_only_the_chosen_completed_buckets_across_the_full_width() {
    use ct_model::annotation::WaveformDisplayWindow;

    let mut annotation = annotation();
    let mut history = dc(0.0, 0.0);
    for (index, values) in [
        (0, [1.0, -1.0]),
        (50, [-1.0, 1.0]),
        (75, [1.0, 1.0]),
        (99, [-1.0, -1.0]),
    ] {
        history[index] = WaveformBucket {
            min: values,
            max: values,
        };
    }
    for (window, left, right) in [
        (WaveformDisplayWindow::OneSecond, 0.0, 79.0),
        (WaveformDisplayWindow::HalfSecond, 35.0, 44.0),
        (WaveformDisplayWindow::QuarterSecond, 0.0, 44.0),
    ] {
        annotation.waveform_window_ms = window;
        let raster = render(&annotation, &history, 1.0);
        assert_eq!(pixel(&raster, 1.0, 1.0, left), COLOR, "{window:?}");
        assert_eq!(pixel(&raster, 1.0, 1.0, right), COLOR, "{window:?}");
        assert_eq!(pixel(&raster, 1.0, 2.0, 18.0)[3], 0, "{window:?}");
        assert_eq!(pixel(&raster, 1.0, 397.0, 35.0), COLOR, "{window:?}");
        assert_eq!(pixel(&raster, 1.0, 397.0, 79.0), COLOR, "{window:?}");
    }
}

#[test]
fn normalized_cache_identity_and_raster_share_finite_sorted_clipped_ranges() {
    let mut raw = dc(-0.0, 0.0);
    raw[0] = WaveformBucket {
        min: [2.0, 0.75],
        max: [-2.0, -0.25],
    };
    raw[1] = WaveformBucket {
        min: [f32::NAN, f32::NEG_INFINITY],
        max: [f32::INFINITY, -0.0],
    };
    let normalized = normalized_waveform(&raw);
    assert_eq!(
        normalized[0],
        WaveformBucket {
            min: [-1.0, -0.25],
            max: [1.0, 0.75]
        }
    );
    assert_eq!(normalized[1], WaveformBucket::default());
    for bucket in normalized {
        for channel in 0..2 {
            assert!(bucket.min[channel].is_finite() && bucket.max[channel].is_finite());
            assert!((-1.0..=1.0).contains(&bucket.min[channel]));
            assert!((-1.0..=1.0).contains(&bucket.max[channel]));
            assert!(bucket.min[channel] <= bucket.max[channel]);
            for value in [bucket.min[channel], bucket.max[channel]] {
                if value == 0.0 {
                    assert_eq!(value.to_bits(), 0);
                }
            }
        }
    }
    assert_eq!(normalized_waveform(&normalized), normalized);
    let original = render(&annotation(), &raw, 1.0);
    let canonical = render(&annotation(), &normalized, 1.0);
    assert!(
        original.rgba == canonical.rgba,
        "normalization used by raster must match cache identity"
    );
}

#[test]
fn missing_waveform_stays_unknown_and_local_time_or_bar_levels_cannot_substitute() {
    let annotation = annotation();
    assert!(rasterize(&annotation, 1.0).is_none());
    assert!(rasterize_at(&annotation, 1.0, Time::ZERO).is_none());
    assert!(rasterize_at_with_levels(&annotation, 1.0, Time::ZERO, Some([1.0; 2])).is_none());
    assert!(rasterize_at_with_audio(&annotation, 1.0, Time::ZERO, Some([1.0; 2]), None).is_none());
    let waveform = dc(0.2, -0.3);
    let first = render(&annotation, &waveform, 1.0);
    let later = rasterize_at_with_audio(
        &annotation,
        1.0,
        Time::from_seconds(123.0),
        Some([1.0; 2]),
        Some(&waveform),
    )
    .unwrap();
    assert!(
        first.rgba == later.rgba,
        "enclosing signal does not restart at clip local time"
    );
    let mut bars = Annotation::audio_level_bars();
    bars.size = [100.0, 60.0];
    let old = rasterize_at_with_levels(&bars, 1.0, Time::ZERO, Some([0.1, 1.0])).unwrap();
    let new =
        rasterize_at_with_audio(&bars, 1.0, Time::ZERO, Some([0.1, 1.0]), Some(&waveform)).unwrap();
    assert!(
        old.rgba == new.rgba,
        "unrelated waveform data leaves bars unchanged"
    );
}

#[test]
fn waveform_preserves_premultiplied_alpha_and_bounded_tiny_large_rasters() {
    let mut annotation = annotation();
    annotation.style.fill = Some([200, 100, 50, 128]);
    let full = [WaveformBucket {
        min: [-1.0; 2],
        max: [1.0; 2],
    }; WAVEFORM_BUCKETS];
    let half = render(&annotation, &full, 1.0);
    assert_eq!(pixel(&half, 1.0, 200.0, 10.0), [100, 50, 25, 128]);
    for (size, scale) in [
        ([0.1, 0.1], 1.0),
        ([16_384.0, 2.0], 2.0),
        ([100.0, 80.0], 0.001),
    ] {
        annotation.size = size;
        let raster = render(&annotation, &full, scale);
        assert!(raster.width > 0 && raster.height > 0);
        assert!(raster.width <= MAX_EDGE as u32 && raster.height <= MAX_EDGE as u32);
        assert!((raster.width as u64 * raster.height as u64) <= MAX_PIXELS as u64);
        assert!(
            raster
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[..3].iter().all(|v| *v <= pixel[3]))
        );
    }
    for size in [
        [0.0, 20.0],
        [-1.0, 20.0],
        [f32::NAN, 20.0],
        [20.0, f32::INFINITY],
    ] {
        annotation.size = size;
        assert!(rasterize_at_with_audio(&annotation, 1.0, Time::ZERO, None, Some(&full)).is_none());
    }
    annotation.size = [100.0, 80.0];
    for scale in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(
            rasterize_at_with_audio(&annotation, scale, Time::ZERO, None, Some(&full)).is_none()
        );
    }
}
