//! Runtime window identity and the engine-to-renderer signed boundary.

use ct_draw::{WaveformBucket, WaveformWindow};
use ct_engine::annotations::AnnotationCache;
use ct_engine::audio_levels::{StereoEnvelope, render_window};
use ct_model::{Annotation, ClipId, Time};

fn annotation() -> Annotation {
    let mut value = Annotation::audio_waveform();
    value.size = [200.0, 100.0];
    value.style.fill = Some([255, 80, 30, 200]);
    value
}

fn signal() -> WaveformWindow {
    [WaveformBucket {
        min: [0.125, -0.5],
        max: [0.25, -0.25],
    }; 100]
}

#[test]
fn conversion_preserves_all_signed_buckets_without_clipping_or_peak_mirroring() {
    let source = std::array::from_fn(|index| StereoEnvelope {
        min: [index as f32 / 100.0, -2.0 - index as f32],
        max: [2.0 + index as f32, -(index as f32) / 100.0],
    });
    let output = render_window(&source);
    for (actual, expected) in output.iter().zip(source) {
        assert_eq!(actual.min, expected.min);
        assert_eq!(actual.max, expected.max);
    }
}

#[test]
fn older_column_change_invalidates_cache_with_same_time_and_latest_peaks() {
    let mut cache = AnnotationCache::new();
    let value = annotation();
    let first = signal();
    let at = Time::from_seconds(1.0);
    let (before, _) = cache
        .image_at_with_audio(ClipId(7), &value, 1.0, at, None, Some(&first))
        .unwrap();
    let (same, _) = cache
        .image_at_with_audio(ClipId(7), &value, 1.0, at, None, Some(&first))
        .unwrap();
    assert_eq!(before.serial, same.serial);
    let mut changed = first;
    changed[0] = WaveformBucket {
        min: [-0.75, 0.5],
        max: [-0.5, 0.75],
    };
    assert_eq!(changed[99], first[99]);
    let (after, _) = cache
        .image_at_with_audio(ClipId(7), &value, 1.0, at, None, Some(&changed))
        .unwrap();
    assert_ne!(before.serial, after.serial);
    assert_ne!(before.rgba, after.rgba);
    assert!(
        cache
            .image_at_with_audio(ClipId(7), &value, 1.0, at, None, None)
            .is_none()
    );
    assert!(
        cache
            .image_at_with_levels(ClipId(7), &value, 1.0, at, Some([1.0; 2]))
            .is_none()
    );
    let silence = [WaveformBucket::default(); 100];
    let (silent, _) = cache
        .image_at_with_audio(ClipId(7), &value, 1.0, at, None, Some(&silence))
        .unwrap();
    assert_ne!(silent.rgba, after.rgba);
    assert!(
        silent
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[3] != 0),
        "known zero draws a trace"
    );
}

#[test]
fn equal_normalized_geometry_reuses_raster_while_bars_ignore_waveform_input() {
    let mut cache = AnnotationCache::new();
    let value = annotation();
    let low = [WaveformBucket {
        min: [-2.0; 2],
        max: [2.0; 2],
    }; 100];
    let high = [WaveformBucket {
        min: [-8.0; 2],
        max: [8.0; 2],
    }; 100];
    let (first, _) = cache
        .image_at_with_audio(ClipId(1), &value, 1.0, Time::ZERO, None, Some(&low))
        .unwrap();
    let (same, _) = cache
        .image_at_with_audio(ClipId(1), &value, 1.0, Time::ZERO, None, Some(&high))
        .unwrap();
    assert_eq!(
        first.serial, same.serial,
        "cache identity follows clipped display geometry"
    );
    let bars = Annotation::audio_level_bars();
    let (before, _) = cache
        .image_at_with_audio(
            ClipId(2),
            &bars,
            1.0,
            Time::ZERO,
            Some([0.25, 0.5]),
            Some(&low),
        )
        .unwrap();
    let (after, _) = cache
        .image_at_with_audio(
            ClipId(2),
            &bars,
            1.0,
            Time::ZERO,
            Some([0.25, 0.5]),
            Some(&high),
        )
        .unwrap();
    assert_eq!(
        before.serial, after.serial,
        "bar identity remains peak-only"
    );
}
