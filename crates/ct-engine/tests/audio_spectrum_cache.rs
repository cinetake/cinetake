//! Runtime display identity includes every band and neither unrelated signal.
use ct_draw::SpectrumDisplay;
use ct_engine::annotations::AnnotationCache;
use ct_engine::audio_levels::{SpectrumBands, render_spectrum};
use ct_model::{Annotation, ClipId, Time};

fn annotation() -> Annotation {
    let mut value = Annotation::audio_spectrum();
    value.size = [320.0, 100.0];
    value.style.fill = Some([240, 80, 20, 200]);
    value
}

fn signal() -> SpectrumDisplay {
    std::array::from_fn(|channel| {
        std::array::from_fn(|band| (band + 1) as f32 / 32.0 * if channel == 0 { 1.0 } else { 0.5 })
    })
}

#[test]
fn conversion_uses_visual_codes_without_a_second_db_transform() {
    let codes = SpectrumBands(std::array::from_fn(|channel| {
        std::array::from_fn(|band| (channel * 32 + band) as u16 * 1000)
    }));
    let rendered = render_spectrum(&codes);
    for (actual, source) in rendered.iter().flatten().zip(codes.0.iter().flatten()) {
        assert_eq!(*actual, f32::from(*source) / 65_535.0);
    }
    let smallest = render_spectrum(&SpectrumBands([[1; 32]; 2]));
    assert!(smallest.iter().flatten().all(|&height| height > 0.0));
}

#[test]
fn interior_band_change_and_channel_swap_invalidate_exactly_this_raster() {
    let mut cache = AnnotationCache::new();
    let value = annotation();
    let first = signal();
    let at = Time::from_seconds(1.0);
    let (before, _) = cache
        .image_at_with_audio_signals(
            ClipId(7),
            &value,
            1.0,
            at,
            Some([0.5; 2]),
            None,
            Some(&first),
        )
        .unwrap();
    let (same, _) = cache
        .image_at_with_audio_signals(
            ClipId(7),
            &value,
            1.0,
            at,
            Some([0.01; 2]),
            None,
            Some(&first),
        )
        .unwrap();
    assert_eq!(
        before.serial, same.serial,
        "spectrum does not depend on peak-only input"
    );
    let mut changed = first;
    changed[0][7] = 0.875;
    assert_eq!(
        changed[0][31], first[0][31],
        "channel maximum stays unchanged"
    );
    let (after, _) = cache
        .image_at_with_audio_signals(ClipId(7), &value, 1.0, at, None, None, Some(&changed))
        .unwrap();
    assert_ne!(before.serial, after.serial);
    assert_ne!(before.rgba, after.rgba);
    changed.swap(0, 1);
    let (swapped, _) = cache
        .image_at_with_audio_signals(ClipId(7), &value, 1.0, at, None, None, Some(&changed))
        .unwrap();
    assert_ne!(after.rgba, swapped.rgba);
    assert!(
        cache
            .image_at_with_audio_signals(ClipId(7), &value, 1.0, at, None, None, None)
            .is_none()
    );
    assert!(
        cache
            .image_at_with_audio(ClipId(7), &value, 1.0, at, Some([1.0; 2]), None)
            .is_none()
    );
    let (silent, _) = cache
        .image_at_with_audio_signals(
            ClipId(7),
            &value,
            1.0,
            at,
            None,
            None,
            Some(&[[0.0; 32]; 2]),
        )
        .unwrap();
    assert!(
        silent
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| pixel[3] == 0)
    );
}

#[test]
fn canonical_geometry_reuses_cache_and_legacy_visualizers_ignore_spectrum() {
    let mut cache = AnnotationCache::new();
    let value = annotation();
    let mut noncanonical = [[2.0; 32]; 2];
    noncanonical[0][0] = -0.0;
    noncanonical[1][0] = f32::NAN;
    let mut canonical = [[1.0; 32]; 2];
    canonical[0][0] = 0.0;
    canonical[1][0] = 0.0;
    let (first, _) = cache
        .image_at_with_audio_signals(
            ClipId(1),
            &value,
            1.0,
            Time::ZERO,
            None,
            None,
            Some(&noncanonical),
        )
        .unwrap();
    let (same, _) = cache
        .image_at_with_audio_signals(
            ClipId(1),
            &value,
            1.0,
            Time::ZERO,
            None,
            None,
            Some(&canonical),
        )
        .unwrap();
    assert_eq!(first.serial, same.serial);
    let waveform = [ct_draw::WaveformBucket {
        min: [-0.5; 2],
        max: [0.5; 2],
    }; 100];
    for (id, value) in [Annotation::audio_level_bars(), Annotation::audio_waveform()]
        .into_iter()
        .enumerate()
    {
        let id = ClipId(id as u64 + 2);
        let (first, _) = cache
            .image_at_with_audio_signals(
                id,
                &value,
                1.0,
                Time::ZERO,
                Some([0.25, 0.5]),
                Some(&waveform),
                Some(&signal()),
            )
            .unwrap();
        let (same, _) = cache
            .image_at_with_audio_signals(
                id,
                &value,
                1.0,
                Time::ZERO,
                Some([0.25, 0.5]),
                Some(&waveform),
                Some(&[[0.0; 32]; 2]),
            )
            .unwrap();
        assert_eq!(first.serial, same.serial);
    }
}
