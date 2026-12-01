//! Handcrafted display heights prove shared geometry without FFT/model inference.

use super::*;
use ct_model::annotation::{Shadow, ShapeKind};
use ct_model::{Annotation, Time};

mod limits;

const COLOR: [u8; 4] = [240, 40, 80, 255];

fn annotation() -> Annotation {
    let mut annotation = Annotation::audio_spectrum();
    annotation.size = [320.0, 100.0];
    annotation.style.fill = Some(COLOR);
    annotation
}

fn render(annotation: &Annotation, signal: &SpectrumDisplay, scale: f32) -> Raster {
    rasterize_with_audio_signals(annotation, scale, Time::ZERO, None, None, Some(signal)).unwrap()
}

fn pixel(raster: &Raster, scale: f32, x: f32, y: f32) -> [u8; 4] {
    raster.pixel(
        ((x + raster.margin) * scale) as u32,
        ((y + raster.margin) * scale) as u32,
    )
}

fn asymmetric() -> SpectrumDisplay {
    let mut signal = [[0.0; 32]; 2];
    signal[0][0] = 1.0;
    signal[0][15] = 0.5;
    signal[1][7] = 0.75;
    signal[1][31] = 0.25;
    signal
}

#[test]
fn linear_heights_keep_channel_lanes_frequency_order_and_both_gaps() {
    for scale in [1.0, 2.0] {
        let raster = render(&annotation(), &asymmetric(), scale);
        for (x, y) in [
            (5.0, 5.0),
            (5.0, 42.0),
            (155.0, 30.0),
            (75.0, 75.0),
            (315.0, 94.0),
        ] {
            assert_eq!(
                pixel(&raster, scale, x, y),
                COLOR,
                "filled ({x},{y}) at {scale}"
            );
        }
        for (x, y) in [
            (155.0, 20.0),
            (75.0, 60.0),
            (315.0, 85.0),
            (5.0, 75.0),
            (315.0, 10.0),
            (5.0, 50.0),
            (10.0, 30.0),
            (319.0, 94.0),
        ] {
            assert_eq!(
                pixel(&raster, scale, x, y)[3],
                0,
                "empty ({x},{y}) at {scale}"
            );
        }
        assert_eq!(raster.pixel(0, 0)[3], 0);
    }
}

#[test]
fn every_band_position_and_channel_changes_geometry_without_changing_channel_maxima() {
    for channel in 0..2 {
        let mut previous = None;
        for band in 0..32 {
            let mut signal = [[0.0; 32]; 2];
            signal[channel][band] = 1.0;
            let raster = render(&annotation(), &signal, 1.0);
            assert_eq!(
                pixel(
                    &raster,
                    1.0,
                    band as f32 * 10.0 + 5.0,
                    if channel == 0 { 20.0 } else { 75.0 }
                ),
                COLOR
            );
            if let Some(old) = previous {
                assert!(
                    raster.rgba != old,
                    "channel {channel} band {band} geometry lost"
                );
            }
            previous = Some(raster.rgba);
        }
    }
    let original = asymmetric();
    let swapped = [original[1], original[0]];
    assert!(
        render(&annotation(), &original, 1.0).rgba != render(&annotation(), &swapped, 1.0).rgba,
        "swapping stereo channels must change raster pixels"
    );
}

#[test]
fn normalization_matches_cache_identity_without_a_second_decibel_mapping() {
    let mut raw = asymmetric();
    for (index, value) in [-0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 2.0]
        .into_iter()
        .enumerate()
    {
        raw[0][index] = value;
    }
    raw[1][0] = 1.0 / 65_535.0;
    let canonical = normalized_spectrum(&raw);
    assert_eq!(&canonical[0][..5], &[0.0; 5]);
    assert_eq!(canonical[0][5], 1.0);
    assert_eq!(
        canonical[1][0],
        1.0 / 65_535.0,
        "positive floor remains positive"
    );
    assert_eq!(
        canonical[0][15], 0.5,
        "display height is already normalized"
    );
    assert_eq!(normalized_spectrum(&canonical), canonical);
    for height in canonical.iter().flatten() {
        assert!(height.is_finite() && (0.0..=1.0).contains(height));
        if *height == 0.0 {
            assert_eq!(height.to_bits(), 0);
        }
    }
    assert!(
        render(&annotation(), &raw, 1.0).rgba == render(&annotation(), &canonical, 1.0).rgba,
        "raw and canonical spectrum heights must render identical pixels"
    );
}

#[test]
fn absent_or_warmup_input_is_blank_and_other_signals_cannot_substitute() {
    let annotation = annotation();
    let waveform = [WaveformBucket {
        min: [-1.0; 2],
        max: [1.0; 2],
    }; WAVEFORM_BUCKETS];
    assert!(rasterize(&annotation, 1.0).is_none());
    assert!(rasterize_at(&annotation, 1.0, Time::ZERO).is_none());
    assert!(rasterize_at_with_levels(&annotation, 1.0, Time::ZERO, Some([1.0; 2])).is_none());
    assert!(
        rasterize_at_with_audio(
            &annotation,
            1.0,
            Time::ZERO,
            Some([1.0; 2]),
            Some(&waveform)
        )
        .is_none()
    );
    assert!(
        rasterize_with_audio_signals(
            &annotation,
            1.0,
            Time::ZERO,
            Some([1.0; 2]),
            Some(&waveform),
            None
        )
        .is_none()
    );
    let silence = render(&annotation, &[[0.0; 32]; 2], 1.0);
    assert!(silence.rgba.iter().all(|&byte| byte == 0));
    let source = asymmetric();
    let first = render(&annotation, &source, 1.0);
    let later = rasterize_with_audio_signals(
        &annotation,
        1.0,
        Time::from_seconds(123.0),
        Some([1.0; 2]),
        Some(&waveform),
        Some(&source),
    )
    .unwrap();
    assert!(
        first.rgba == later.rgba,
        "enclosing signal is independent of clip-local time"
    );
    assert!(
        first.rgba != silence.rgba,
        "nonzero spectrum must render different pixels from silence"
    );
}

#[test]
fn fill_alpha_shadow_and_transparency_follow_the_shared_raster_pipeline() {
    let mut annotation = annotation();
    let source = asymmetric();
    annotation.style.fill = Some([200, 100, 50, 128]);
    let half = render(&annotation, &source, 1.0);
    assert_eq!(pixel(&half, 1.0, 5.0, 20.0), [100, 50, 25, 128]);
    annotation.style.fill = Some(COLOR);
    annotation.style.shadow = Some(Shadow {
        color: [0, 0, 0, 255],
        offset: [4.0, 4.0],
        blur: 0.0,
    });
    let shadow = render(&annotation, &source, 1.0);
    assert_eq!(pixel(&shadow, 1.0, 11.0, 20.0), [0, 0, 0, 255]);
    for fill in [None, Some([200, 100, 50, 0])] {
        annotation.style.fill = fill;
        let blank = render(&annotation, &source, 1.0);
        assert!(blank.rgba.iter().all(|&byte| byte == 0));
    }
}

#[test]
fn legacy_wrappers_and_unrelated_annotations_keep_their_exact_pixels() {
    let waveform = [WaveformBucket {
        min: [-0.2, 0.25],
        max: [0.75, 0.5],
    }; WAVEFORM_BUCKETS];
    for annotation in [
        Annotation::audio_waveform(),
        Annotation::audio_level_bars(),
        Annotation::shape(ShapeKind::Ellipse, COLOR),
    ] {
        let old = rasterize_at_with_audio(
            &annotation,
            0.5,
            Time::ZERO,
            Some([0.1, 1.0]),
            Some(&waveform),
        )
        .unwrap();
        let new = rasterize_with_audio_signals(
            &annotation,
            0.5,
            Time::ZERO,
            Some([0.1, 1.0]),
            Some(&waveform),
            Some(&asymmetric()),
        )
        .unwrap();
        assert_eq!(
            (old.width, old.height, old.margin),
            (new.width, new.height, new.margin)
        );
        assert!(
            old.rgba == new.rgba,
            "extra spectrum input must preserve legacy pixels"
        );
    }
}
