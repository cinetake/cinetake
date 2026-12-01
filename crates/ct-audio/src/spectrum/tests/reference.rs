use super::*;

/// Slow independent direct transform of one explicitly sliced trailing window.
/// It uses no FFT plan, ring indexing or production normalization helper.
fn dft(samples: &[f32], end: usize, channel: usize, bin: usize) -> f64 {
    let start = end - 2048;
    let mut real = 0.0;
    let mut imaginary = 0.0;
    let mut coherent_gain = 0.0;
    for index in 0..2048 {
        let taper = (1.0 - (2.0 * std::f64::consts::PI * index as f64 / 2048.0).cos()) / 2.0;
        let phase = 2.0 * std::f64::consts::PI * bin as f64 * index as f64 / 2048.0;
        let sample = f64::from(samples[(start + index) * 2 + channel]);
        coherent_gain += taper;
        real += sample * taper * phase.cos();
        imaginary -= sample * taper * phase.sin();
    }
    let sides = if bin == 0 || bin == 1024 { 1.0 } else { 2.0 };
    real.hypot(imaginary) * sides / coherent_gain
}

#[test]
fn actual_bins_match_independent_direct_transform_after_ring_wraps() {
    let samples = signal(4320, |index| {
        let random = ((index * 109 + 31) % 1021) as f32 / 1021.0 - 0.5;
        [
            random + sine(index, 23, 0.4),
            -random * 0.7 + sine(index, 173, 0.9),
        ]
    });
    for frame in collect(&samples, 167) {
        for channel in 0..2 {
            for bin in [0, 1, 2, 7, 23, 31, 64, 127, 173, 255, 511, 767, 1023, 1024] {
                let expected = dft(&samples, frame.end_frame as usize, channel, bin);
                assert!(
                    (frame.amplitudes[channel][bin] - expected).abs() < 0.000_000_001,
                    "end {} channel {channel} bin {bin}: {} != {expected}",
                    frame.end_frame,
                    frame.amplitudes[channel][bin]
                );
            }
        }
    }
}

#[test]
fn impulses_obey_exact_trailing_window_boundaries_and_periodic_hann() {
    let mut samples = vec![0.0; 2880 * 2];
    // The first four impulses straddle the first window's left edge. Later
    // impulses distinguish its center, right edge and the next unpublished sample.
    for (frame, amplitude) in [
        (0, 0.9),
        (351, 0.8),
        (352, 0.7),
        (353, 0.6),
        (1376, 0.5),
        (2399, 0.4),
        (2400, 0.3),
    ] {
        samples[frame * 2] = amplitude;
        samples[frame * 2 + 1] = -amplitude * 0.5;
    }
    let frames = collect(&samples, 1);
    assert_eq!(
        frames
            .iter()
            .map(|frame| frame.end_frame)
            .collect::<Vec<_>>(),
        [2400, 2880]
    );
    for frame in frames {
        for channel in 0..2 {
            for bin in [0, 1, 19, 263, 1024] {
                let expected = dft(&samples, frame.end_frame as usize, channel, bin);
                assert!((frame.amplitudes[channel][bin] - expected).abs() < 0.000_000_000_1);
            }
        }
    }
}

#[test]
fn startup_prefix_is_omitted_and_future_samples_cannot_change_a_published_frame() {
    let mut samples = vec![0.0; 2880 * 2];
    for frame in 0..352 {
        samples[frame * 2] = 1.0;
    }
    // The window starts at 352; the periodic-Hann weight at that exact frame is 0.
    samples[352 * 2] = 1.0;
    samples[2400 * 2] = 0.5;
    let frames = collect(&samples, 2880);
    assert!(
        frames[0]
            .amplitudes
            .iter()
            .flatten()
            .all(|&value| value == 0.0)
    );
    assert!(
        frames[1].amplitudes[0]
            .iter()
            .any(|&value| value > 0.000_001)
    );
    let prefix_only = collect(&samples[..2400 * 2], 13);
    assert_eq!(prefix_only[0], frames[0]);
}
