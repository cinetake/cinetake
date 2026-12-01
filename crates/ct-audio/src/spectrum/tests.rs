//! Independent generated signal expectations; no devices or media files.

use super::*;

mod reference;
mod state;

fn signal(frames: usize, sample: impl Fn(usize) -> [f32; 2]) -> Vec<f32> {
    (0..frames).flat_map(sample).collect()
}

fn sine(frame: usize, bin: usize, amplitude: f64) -> f32 {
    (amplitude * (std::f64::consts::TAU * bin as f64 * frame as f64 / WINDOW_FRAMES as f64).sin())
        as f32
}

fn collect(samples: &[f32], chunks: usize) -> Vec<SpectrumFrame> {
    let mut analyzer = SpectrumAnalyzer::new();
    let mut output = Vec::new();
    for chunk in samples.chunks(chunks * 2) {
        analyzer
            .push(chunk, |frame| output.push(frame.clone()))
            .unwrap();
    }
    assert_eq!(analyzer.position(), (samples.len() / 2) as u64);
    output
}

fn near(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 0.000_002,
        "{actual} != {expected}"
    );
}

#[test]
fn full_windows_only_publish_on_the_canonical_hop_grid() {
    assert_eq!(FIRST_END_FRAME, 2400);
    let mut analyzer = SpectrumAnalyzer::new();
    let mut ends = Vec::new();
    for frames in [2047, 1, 351] {
        analyzer
            .push(&vec![0.0; frames * 2], |frame| ends.push(frame.end_frame))
            .unwrap();
        assert!(ends.is_empty(), "partial or misaligned window published");
    }
    analyzer
        .push(&[0.0, 0.0], |frame| ends.push(frame.end_frame))
        .unwrap();
    assert_eq!(ends, [2400]);
    analyzer
        .push(&[0.0; HOP_FRAMES * 2 - 2], |frame| {
            ends.push(frame.end_frame)
        })
        .unwrap();
    assert_eq!(ends, [2400]);
    analyzer
        .push(&[0.0, 0.0], |frame| ends.push(frame.end_frame))
        .unwrap();
    assert_eq!(ends, [2400, 2880]);
    analyzer
        .push(&[], |_| panic!("empty push emitted a window"))
        .unwrap();
}

#[test]
fn silence_is_finite_exact_zero_in_both_channels() {
    let frames = collect(&vec![0.0; 6000 * 2], 73);
    assert_eq!(frames.len(), 8);
    for frame in frames {
        assert!(frame.amplitudes.iter().flatten().all(|&value| value == 0.0));
    }
}

#[test]
fn aligned_sines_keep_peak_amplitude_and_channel_polarity_independent() {
    let samples = signal(6000, |index| {
        let value = sine(index, 37, 0.75);
        [value, -value]
    });
    for frame in collect(&samples, 480) {
        for amplitudes in &frame.amplitudes {
            near(amplitudes[37], 0.75);
            near(amplitudes[36], 0.375);
            near(amplitudes[38], 0.375);
            near(amplitudes[0], 0.0);
            near(amplitudes[100], 0.0);
        }
        assert_eq!(frame.amplitudes[0], frame.amplitudes[1]);
    }
}

#[test]
fn two_tones_and_asymmetric_channels_preserve_independent_bin_amplitudes() {
    let samples = signal(3840, |index| {
        [
            sine(index, 19, 0.25) + sine(index, 113, 0.625),
            sine(index, 71, 1.5),
        ]
    });
    for frame in collect(&samples, 211) {
        for (channel, bin, amplitude) in [(0, 19, 0.25), (0, 113, 0.625), (1, 71, 1.5)] {
            near(frame.amplitudes[channel][bin], amplitude);
            near(frame.amplitudes[channel][bin - 1], amplitude * 0.5);
            near(frame.amplitudes[channel][bin + 1], amplitude * 0.5);
        }
        near(frame.amplitudes[0][71], 0.0);
        near(frame.amplitudes[1][19], 0.0);
        near(frame.amplitudes[1][113], 0.0);
    }
}

#[test]
fn dc_and_nyquist_use_single_sided_endpoint_factors() {
    let samples = signal(3360, |index| {
        [0.625, if index % 2 == 0 { 1.25 } else { -1.25 }]
    });
    for frame in collect(&samples, 13) {
        near(frame.amplitudes[0][0], 0.625);
        near(frame.amplitudes[0][1], 0.625);
        near(frame.amplitudes[0][2], 0.0);
        near(frame.amplitudes[1][BINS - 1], 1.25);
        near(frame.amplitudes[1][BINS - 2], 1.25);
        near(frame.amplitudes[1][BINS - 3], 0.0);
    }
}

#[test]
fn a_single_active_channel_never_leaks_to_the_other_channel() {
    for channel in 0..2 {
        let samples = signal(2400, |index| {
            let mut sample = [0.0; 2];
            sample[channel] = sine(index, 83, 0.5);
            sample
        });
        let frames = collect(&samples, 37);
        near(frames[0].amplitudes[channel][83], 0.5);
        assert!(
            frames[0].amplitudes[1 - channel]
                .iter()
                .all(|&value| value == 0.0)
        );
    }
}

#[test]
fn arbitrary_even_chunking_produces_identical_complete_frames() {
    let samples = signal(8177, |index| {
        [
            sine(index, 31, 0.3) + if index % 701 == 0 { 0.7 } else { 0.0 },
            sine(index, 211, 0.8) - if index % 401 == 0 { 0.2 } else { 0.0 },
        ]
    });
    let expected = collect(&samples, 8177);
    for chunk in [1, 17, 479, 480, 481, 2047, 2048, 2401] {
        assert_eq!(collect(&samples, chunk), expected, "chunk size {chunk}");
    }
}

#[test]
fn full_finite_f32_range_is_not_clipped_or_overflowed() {
    let samples = signal(2880, |index| {
        [f32::MAX, if index % 2 == 0 { f32::MAX } else { -f32::MAX }]
    });
    for frame in collect(&samples, 480) {
        assert!(
            frame
                .amplitudes
                .iter()
                .flatten()
                .all(|value| value.is_finite() && *value >= 0.0)
        );
        for (channel, bin) in [(0, 0), (1, BINS - 1)] {
            let relative = frame.amplitudes[channel][bin] / f64::from(f32::MAX);
            assert!(
                (relative - 1.0).abs() < 0.000_000_1,
                "relative amplitude {relative}"
            );
        }
    }
}
