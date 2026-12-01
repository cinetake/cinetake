//! Independent generated-signal checks for the agreed streaming spectrum API.
use super::*;

type Output = (u64, [[f64; BINS]; 2]);

fn collect(samples: &[f32], chunk_frames: usize) -> Vec<Output> {
    let mut analyzer = SpectrumAnalyzer::new();
    let mut outputs = Vec::new();
    for chunk in samples.chunks(chunk_frames * 2) {
        analyzer
            .push(chunk, |frame| {
                outputs.push((frame.end_frame, frame.amplitudes))
            })
            .unwrap();
    }
    assert_eq!(analyzer.position(), (samples.len() / 2) as u64);
    outputs
}

fn near(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "actual={actual:e}, expected={expected:e}, tolerance={tolerance:e}"
    );
}

fn signal(frames: usize, sample: impl FnMut(usize) -> [f32; 2]) -> Vec<f32> {
    (0..frames).flat_map(sample).collect()
}

#[test]
fn output_clock_waits_for_the_first_complete_hop_aligned_window() {
    let mut analyzer = SpectrumAnalyzer::default();
    analyzer
        .push(&[], |_| panic!("empty input emitted a spectrum"))
        .unwrap();
    assert_eq!(analyzer.position(), 0);
    analyzer
        .push(&vec![0.0; 2 * (FIRST_END_FRAME as usize - 1)], |_| {
            panic!("early spectrum")
        })
        .unwrap();
    let mut ends = Vec::new();
    analyzer
        .push(&[0.0, 0.0], |frame| {
            ends.push(frame.end_frame);
            assert!(
                frame
                    .amplitudes
                    .iter()
                    .flatten()
                    .all(|amplitude| *amplitude == 0.0)
            );
        })
        .unwrap();
    assert_eq!(ends, vec![2_400]);
    analyzer
        .push(&vec![0.0; 2 * (2 * HOP_FRAMES + 17)], |frame| {
            ends.push(frame.end_frame)
        })
        .unwrap();
    assert_eq!(ends, vec![2_400, 2_880, 3_360]);
    assert_eq!(analyzer.position(), 3_377);
    assert_eq!(WINDOW_FRAMES, 2_048);
    assert_eq!(BINS, 1_025);
    assert_eq!(SAMPLE_RATE, 48_000);
}

#[test]
fn periodic_hann_has_the_documented_dc_and_nyquist_neighbor_amplitudes() {
    let input = signal(2_400, |frame| {
        [0.25, if frame % 2 == 0 { 0.5 } else { -0.5 }]
    });
    let outputs = collect(&input, 137);
    assert_eq!(outputs.len(), 1);
    for bin in 0..BINS {
        let dc = if bin <= 1 { 0.25 } else { 0.0 };
        let nyquist = if bin >= BINS - 2 { 0.5 } else { 0.0 };
        near(outputs[0].1[0][bin], dc, 2e-12);
        near(outputs[0].1[1][bin], nyquist, 2e-12);
    }
}

#[test]
fn coherent_tones_keep_channel_identity_and_hann_main_lobes() {
    let input = signal(2_400, |frame| {
        let phase = std::f64::consts::TAU * frame as f64 / 2_048.0;
        [
            (0.375 * (37.0 * phase).sin()) as f32,
            (0.125 * (211.0 * phase).sin()) as f32,
        ]
    });
    let outputs = collect(&input, 481);
    for (channel, center, peak) in [(0, 37, 0.375), (1, 211, 0.125)] {
        for bin in 0..BINS {
            let expected = if bin == center {
                peak
            } else if bin.abs_diff(center) == 1 {
                peak / 2.0
            } else {
                0.0
            };
            near(outputs[0].1[channel][bin], expected, 2e-8);
        }
    }
}

#[test]
fn opposite_polarity_stereo_is_not_combined_or_cancelled() {
    let input = signal(3_840, |frame| {
        let value = (0.25 * (std::f64::consts::TAU * 63.0 * frame as f64 / 2_048.0).sin()) as f32;
        [value, -value]
    });
    for (_, spectrum) in collect(&input, 101) {
        assert_eq!(spectrum[0], spectrum[1]);
        near(spectrum[0][63], 0.25, 2e-8);
    }
}

#[test]
fn startup_discard_and_window_edge_impulses_follow_the_actual_trailing_window() {
    for at in [0, 351, 352, 352 + 1_024, 2_399] {
        let input = signal(2_400, |frame| [if frame == at { 1.0 } else { 0.0 }, 0.0]);
        let spectrum = collect(&input, 97).remove(0).1;
        let weight = if at < 352 {
            0.0
        } else {
            0.5 - 0.5 * (std::f64::consts::TAU * (at - 352) as f64 / 2_048.0).cos()
        };
        for (bin, (&left, &right)) in spectrum[0].iter().zip(&spectrum[1]).enumerate() {
            let factor = if bin == 0 || bin == BINS - 1 {
                1.0
            } else {
                2.0
            };
            near(left, weight * factor / 1_024.0, 2e-14);
            assert_eq!(right, 0.0);
        }
    }
}

#[test]
fn chunk_partitioning_cannot_change_any_spectrum_or_timestamp() {
    let input = signal(7_391, |frame| {
        let first = ((frame * 73 + 19) % 997) as f32 / 997.0 - 0.5;
        let second = ((frame * 31 + 7) % 313) as f32 / 313.0 - 0.5;
        [first, second]
    });
    let whole = collect(&input, input.len() / 2);
    for chunk in [1, 7, 127, 479, 480, 481, 2_047, 2_048, 2_401] {
        assert_eq!(collect(&input, chunk), whole, "chunk size {chunk}");
    }
}

#[test]
fn invalid_push_is_atomic_even_when_its_valid_prefix_would_emit() {
    let prefix = signal(2_399, |frame| [(frame % 31) as f32 / 31.0, -0.125]);
    let suffix = signal(961, |frame| [0.0625, (frame % 17) as f32 / 17.0]);
    let expected = collect(&[prefix.clone(), suffix.clone()].concat(), 17);
    for bad in [
        vec![0.0],
        [vec![0.0; 1_919], vec![f32::NAN]].concat(),
        [vec![0.0; 1_918], vec![f32::INFINITY, 0.0]].concat(),
        [vec![f32::NEG_INFINITY, 0.0], vec![0.0; 1_918]].concat(),
    ] {
        let mut analyzer = SpectrumAnalyzer::new();
        analyzer
            .push(&prefix, |_| panic!("prefix emitted"))
            .unwrap();
        let mut invalid_publications = 0;
        assert!(analyzer.push(&bad, |_| invalid_publications += 1).is_err());
        assert_eq!(invalid_publications, 0);
        assert_eq!(analyzer.position(), 2_399);
        let mut actual = Vec::new();
        analyzer
            .push(&suffix, |frame| {
                actual.push((frame.end_frame, frame.amplitudes))
            })
            .unwrap();
        assert_eq!(actual, expected, "a rejected push changed future windows");
    }
}

#[test]
fn finite_full_scale_input_can_produce_finite_amplitude_above_f32_max() {
    let input = signal(2_400, |frame| {
        let value = if frame % 128 < 64 {
            f32::MAX
        } else {
            -f32::MAX
        };
        [value, -value]
    });
    let output = collect(&input, 480).remove(0).1;
    assert!(
        output
            .iter()
            .flatten()
            .all(|amplitude| amplitude.is_finite() && *amplitude >= 0.0)
    );
    assert!(output[0][16] > f64::from(f32::MAX) * 1.25);
    assert!(output[0][16] < f64::from(f32::MAX) * 1.30);
    assert_eq!(output[0], output[1]);
}

#[test]
fn every_bin_matches_a_direct_dft_of_the_actual_windowed_f32_input() {
    let input = signal(2_400, |frame| {
        [
            ((frame * 73 + 19) % 997) as f32 / 997.0 - 0.5,
            ((frame * 31 + 7) % 313) as f32 / 313.0 - 0.5,
        ]
    });
    let output = collect(&input, 101).remove(0).1;
    let window: Vec<_> = (0..2_048)
        .map(|n| 0.5 - 0.5 * (std::f64::consts::TAU * n as f64 / 2_048.0).cos())
        .collect();
    let sum: f64 = window.iter().sum();
    for (bin, (&left, &right)) in output[0].iter().zip(&output[1]).enumerate() {
        let mut real = [0.0_f64; 2];
        let mut imaginary = [0.0_f64; 2];
        for (n, weight) in window.iter().enumerate() {
            let phase = -std::f64::consts::TAU * bin as f64 * n as f64 / 2_048.0;
            let (sin, cos) = phase.sin_cos();
            for channel in 0..2 {
                let value = f64::from(input[2 * (352 + n) + channel]) * weight;
                real[channel] += value * cos;
                imaginary[channel] += value * sin;
            }
        }
        let multiplier = (if bin == 0 || bin == BINS - 1 {
            1.0
        } else {
            2.0
        }) / sum;
        for (channel, amplitude) in [(0, left), (1, right)] {
            near(
                amplitude,
                real[channel].hypot(imaginary[channel]) * multiplier,
                2e-11,
            );
        }
    }
}
