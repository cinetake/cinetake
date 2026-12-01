use std::cell::Cell;

use super::*;

// These inputs and assertions are frozen before any FFT/matcher execution. The
// recurrence is integer-defined and independent of the correlation algorithm.
fn noise(length: usize, mut state: u32) -> Vec<f32> {
    (0..length)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            if state & 1 == 0 { -0.25 } else { 0.25 }
        })
        .collect()
}

fn delayed(reference: &[f32], delay: usize) -> Vec<f32> {
    let mut target = noise(delay, 0xa128_3b71);
    target.extend_from_slice(&reference[..reference.len() - delay]);
    target
}

#[test]
fn positive_and_negative_delays_have_literal_sign_and_real_overlap() {
    let reference = noise(64_000, 0x51a8_3d69);
    let target = delayed(&reference, 731);
    let forward = estimate(&reference, &target, &|| false).unwrap();
    assert_eq!(forward.lag_samples, 731);
    assert_eq!(
        (
            forward.reference_overlap_start,
            forward.reference_overlap_end
        ),
        (0, 63_269)
    );
    assert!(forward.similarity > 0.999_999_999);
    assert!(forward.signed_correlation > 0.999_999_999);
    assert!(forward.margin >= 0.15);
    let reverse = estimate(&target, &reference, &|| false).unwrap();
    assert_eq!(reverse.lag_samples, -731);
    assert_eq!(
        (
            reverse.reference_overlap_start,
            reverse.reference_overlap_end
        ),
        (731, 64_000)
    );
}

#[test]
fn one_sample_and_zero_offsets_do_not_snap_to_frames() {
    let reference = noise(56_000, 0xe157_2a49);
    let same = estimate(&reference, &reference, &|| false).unwrap();
    assert_eq!(same.lag_samples, 0);
    let target = delayed(&reference, 1);
    let offset = estimate(&reference, &target, &|| false).unwrap();
    assert_eq!(offset.lag_samples, 1);
    assert_eq!(offset.reference_overlap_end, 55_999);
}

#[test]
fn gain_inversion_dc_and_independent_noise_keep_the_constructed_delay() {
    let reference = noise(64_000, 0x781d_aa39);
    let base = delayed(&reference, 947);
    let perturbation = noise(base.len(), 0x6173_10b5);
    let target: Vec<_> = base
        .iter()
        .zip(perturbation)
        .map(|(&sample, noise)| -2.0 * sample + 0.25 + noise / 16.0)
        .collect();
    let offset = estimate(&reference, &target, &|| false).unwrap();
    assert_eq!(offset.lag_samples, 947);
    assert!(offset.similarity > 0.95);
    assert!(offset.signed_correlation < -0.95);
    assert_eq!(
        (offset.reference_overlap_start, offset.reference_overlap_end),
        (0, 63_053)
    );
}

#[test]
fn large_dc_is_removed_but_small_original_unit_variation_stays_below_gate() {
    let pattern = noise(56_000, 0xe145_79b3);
    let shifted = delayed(&pattern, 317);
    let adjacent = |base: f32, data: &[f32]| -> Vec<f32> {
        data.iter()
            .map(|&sample| {
                if sample < 0.0 {
                    base
                } else {
                    f32::from_bits(base.to_bits() + 1)
                }
            })
            .collect()
    };
    let reference = adjacent(100_000_000.0, &pattern);
    let target = adjacent(100_000_000.0, &shifted);
    let estimate = super::estimate(&reference, &target, &|| false).unwrap();
    assert_eq!(estimate.lag_samples, 317);
    assert!(estimate.similarity > 0.999_999_999);
    let reference = adjacent(1.0, &pattern);
    let target = adjacent(1.0, &shifted);
    assert_eq!(
        super::estimate(&reference, &target, &|| false),
        Err(AlignmentError::LowEnergy)
    );
}

#[test]
fn unrelated_generated_signals_refuse_low_similarity() {
    let reference = noise(64_000, 0x31b8_03e5);
    let target = noise(64_000, 0x9a13_5c7f);
    assert_eq!(
        estimate(&reference, &target, &|| false),
        Err(AlignmentError::LowSimilarity)
    );
}

#[test]
fn periodic_48081_fixture_refuses_global_ambiguity() {
    let periodic: Vec<_> = (0..48_081)
        .map(|index| [1.0, 0.0, -1.0, 0.0][index % 4])
        .collect();
    assert_eq!(
        estimate(&periodic, &periodic, &|| false),
        Err(AlignmentError::Ambiguous)
    );
}

#[test]
fn exactly_three_seconds_has_no_outside_competitor() {
    let reference = noise(48_000, 0x4b17_9da3);
    assert_eq!(
        estimate(&reference, &reference, &|| false),
        Err(AlignmentError::Ambiguous)
    );
}

#[test]
fn silence_dc_and_below_threshold_varying_audio_refuse() {
    for value in [0.0, 0.25, -0.25, f32::MAX] {
        let data = vec![value; 48_100];
        assert_eq!(
            estimate(&data, &data, &|| false),
            Err(AlignmentError::LowEnergy)
        );
    }
    let quiet: Vec<_> = (0..48_100)
        .map(|index| if index % 2 == 0 { 0.00001 } else { -0.00001 })
        .collect();
    assert_eq!(
        estimate(&quiet, &quiet, &|| false),
        Err(AlignmentError::LowEnergy)
    );
}

#[test]
fn digital_silence_at_a_crop_edge_does_not_refuse_an_alignable_pair() {
    // Every lag whose overlap lies within the silence sees one constant conditioned
    // value. Rounded prefix sums give that window a variance of a few ulps of either
    // sign: it must be skipped like any quiet window, not refuse the whole analysis.
    let silence = vec![0.0; 56_000];
    let signal = noise(64_000, 0x2c9e_51b3);
    let leading: Vec<f32> = silence.iter().chain(&signal).copied().collect();
    let trailing: Vec<f32> = signal.iter().chain(&silence).copied().collect();
    for reference in [leading, trailing] {
        let target = delayed(&reference, 731);
        let forward = estimate(&reference, &target, &|| false).unwrap();
        assert_eq!(forward.lag_samples, 731);
        assert!(forward.similarity > 0.999_999);
        let reverse = estimate(&target, &reference, &|| false).unwrap();
        assert_eq!(reverse.lag_samples, -731);
    }
}

#[test]
fn rounding_noise_in_a_constant_window_reads_as_zero_variance() {
    // A constant stretch of 0.3 after a varied prefix: the difference of the large
    // prefix values rounds, but within the rounding bound it is no evidence.
    let mut input = noise(48_000, 0x7e11_4c2d);
    input.extend(std::iter::repeat_n(0.3, 50_000));
    let conditioning = Conditioning::new(&input, &|| false).unwrap();
    let mut buffer = vec![Complex::new(0.0, 0.0); input.len()];
    let prefix = Prefix::populate(&input, conditioning, &mut buffer, &|| false).unwrap();
    for start in (48_000..60_000).step_by(997) {
        let moments = prefix.moments(start, input.len()).unwrap();
        assert!(moments.variance >= 0.0, "start {start}");
        assert!(moments.rms < RMS_MIN, "start {start}");
    }
}

#[test]
fn nonfinite_second_input_is_not_hidden_by_constant_first_input() {
    let reference = vec![0.0; 48_100];
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut target = vec![0.0; 48_100];
        target[48_099] = value;
        assert_eq!(
            estimate(&reference, &target, &|| false),
            Err(AlignmentError::NonFinite)
        );
    }
}

#[test]
fn input_bounds_and_cancellation_are_explicit() {
    let valid = noise(48_100, 0x4713_cda9);
    assert_eq!(estimate(&[], &valid, &|| false), Err(AlignmentError::Input));
    assert_eq!(
        estimate(&valid[..47_999], &valid, &|| false),
        Err(AlignmentError::TooShort)
    );
    assert_eq!(
        estimate(&vec![0.0; 960_001], &valid, &|| false),
        Err(AlignmentError::Input)
    );
    assert_eq!(
        estimate(&valid, &valid, &|| true),
        Err(AlignmentError::Cancelled)
    );
    let calls = Cell::new(0);
    let cancel = || {
        calls.set(calls.get() + 1);
        calls.get() >= 4
    };
    assert_eq!(
        estimate(&valid, &valid, &cancel),
        Err(AlignmentError::Cancelled)
    );
    assert_eq!(calls.get(), 4);
}

// This oracle does not use FFT, prefix sums, conditioning, overlap index helpers
// or the production covariance formula. It enumerates pairs, then centers them.
fn direct(reference: &[f32], target: &[f32], lag: i64) -> Option<(usize, usize, f64)> {
    let pairs: Vec<_> = reference
        .iter()
        .enumerate()
        .filter_map(|(index, &sample)| {
            usize::try_from(index as i64 + lag)
                .ok()
                .and_then(|other| target.get(other))
                .map(|&other| (index, f64::from(sample), f64::from(other)))
        })
        .collect();
    if pairs.len() < 3 {
        return None;
    }
    let n = pairs.len() as f64;
    let left_mean = pairs.iter().map(|pair| pair.1).sum::<f64>() / n;
    let right_mean = pairs.iter().map(|pair| pair.2).sum::<f64>() / n;
    let mut numerator = 0.0;
    let mut left_energy = 0.0;
    let mut right_energy = 0.0;
    for (_, left, right) in &pairs {
        let left = left - left_mean;
        let right = right - right_mean;
        numerator += left * right;
        left_energy += left * left;
        right_energy += right * right;
    }
    if left_energy == 0.0 || right_energy == 0.0 {
        return None;
    }
    Some((
        pairs[0].0,
        pairs.last().unwrap().0 + 1,
        numerator / (left_energy.sqrt() * right_energy.sqrt()),
    ))
}

#[test]
fn every_small_overlap_agrees_with_independent_direct_centered_oracle() {
    let reference = [0.5, -0.25, 0.75, 0.125, -0.75, 0.25];
    let target = [0.25, 0.5, -0.25, 0.75, 0.125, -0.75, 0.25, -0.5];
    let correlation = Correlation::new(&reference, &target, &|| false).unwrap();
    for lag in -6..=8 {
        match (
            correlation.at(lag, 3).unwrap(),
            direct(&reference, &target, lag),
        ) {
            (Some(actual), Some((start, end, expected))) => {
                assert_eq!((actual.start, actual.end), (start, end), "lag {lag}");
                assert!(
                    (actual.correlation - expected).abs() < 1e-12,
                    "lag {lag}: {} vs {expected}",
                    actual.correlation
                );
            }
            (None, None) => {}
            _ => panic!("different real-overlap eligibility at lag {lag}"),
        }
    }
    assert!((correlation.at(1, 3).unwrap().unwrap().correlation - 1.0).abs() < 1e-12);
}

fn decision(scores: &[(i64, f64)]) -> Result<Estimate, AlignmentError> {
    select_estimate(
        -100..=100,
        |lag| {
            Ok(scores.iter().find(|pair| pair.0 == lag).map(|pair| Scored {
                lag,
                correlation: pair.1,
                start: 0,
                end: 48_000,
            }))
        },
        &|| false,
    )
}

#[test]
fn global_neighbor_tie_and_missing_outside_competitor_are_independent_refusals() {
    assert_eq!(
        decision(&[(0, 0.95), (2, 0.950_000_000_5), (100, 0.3)]),
        Err(AlignmentError::Ambiguous)
    );
    assert_eq!(
        decision(&[(0, 0.95), (1, 0.9)]),
        Err(AlignmentError::Ambiguous)
    );
    assert_eq!(
        decision(&[(0, 0.95), (80, 0.4)]),
        Err(AlignmentError::Ambiguous)
    );
    let accepted = decision(&[(0, 0.875), (81, 0.625)]).unwrap();
    assert_eq!(accepted.margin, 0.25);
    assert_eq!(
        decision(&[(0, 0.75), (81, 0.25)]),
        Err(AlignmentError::LowSimilarity)
    );
    assert_eq!(
        decision(&[(0, 0.875), (81, 0.75)]),
        Err(AlignmentError::LowMargin)
    );
}

#[test]
fn display_clamping_does_not_change_tie_or_margin_decisions() {
    let raw_best = 1.0 + 0.5e-9;
    let accepted = decision(&[(0, raw_best), (1, 1.0 - 0.6e-9), (100, 0.5)]).unwrap();
    assert_eq!(accepted.similarity, 1.0);
    assert_eq!(accepted.signed_correlation, 1.0);
    assert_eq!(accepted.margin, raw_best - 0.5);
}

#[test]
fn cancellation_interrupts_the_lag_scan_without_a_result() {
    let polls = Cell::new(0);
    let evaluations = Cell::new(0);
    let result = select_estimate(
        -10_000..=10_000,
        |_| {
            evaluations.set(evaluations.get() + 1);
            Ok(None)
        },
        &|| {
            polls.set(polls.get() + 1);
            polls.get() == 2
        },
    );
    assert_eq!(result, Err(AlignmentError::Cancelled));
    assert_eq!(evaluations.get(), 4096);
}

#[test]
fn maximum_crop_uses_linear_padding_and_preserves_zero_lag() {
    let reference = noise(960_000, 0x8b71_23d5);
    let result = estimate(&reference, &reference, &|| false).unwrap();
    assert_eq!(result.lag_samples, 0);
    assert_eq!(
        (result.reference_overlap_start, result.reference_overlap_end),
        (0, 960_000)
    );
    assert!(result.similarity > 0.999_999_999);
}

#[test]
fn adjacent_f32_values_straddle_the_original_unit_rms_gate() {
    for (bits, eligible) in [(0x38d1_b717, false), (0x38d1_b718, true)] {
        let value = f32::from_bits(bits);
        let input: Vec<_> = (0..48_100)
            .map(|index| if index % 2 == 0 { value } else { -value })
            .collect();
        let correlation = Correlation::new(&input, &input, &|| false).unwrap();
        assert_eq!(
            correlation.at(0, MIN_OVERLAP_FRAMES).unwrap().is_some(),
            eligible,
            "literal bits {bits:08x}"
        );
    }
}

#[test]
fn finite_maximum_samples_do_not_overflow_squared_energy() {
    let input: Vec<_> = (0..48_100)
        .map(|index| if index % 2 == 0 { f32::MAX } else { -f32::MAX })
        .collect();
    let correlation = Correlation::new(&input, &input, &|| false).unwrap();
    let score = correlation.at(0, MIN_OVERLAP_FRAMES).unwrap().unwrap();
    assert!(score.correlation.is_finite());
    assert!((score.correlation - 1.0).abs() <= 1e-9);
}

#[test]
fn a_negative_variance_aborts_selection_instead_of_hiding_a_competitor() {
    let broken = Prefix {
        sums: vec![0.0, 2.0],
        squares: vec![0.0, 1.0],
        scale: 1.0,
    };
    assert!(matches!(
        broken.moments(0, 1),
        Err(AlignmentError::Numerical)
    ));
    let result = select_estimate(
        0..=100,
        |lag| {
            if lag == 100 {
                broken.moments(0, 1)?;
            }
            Ok((lag == 0).then_some(Scored {
                lag,
                correlation: 0.95,
                start: 0,
                end: 48_000,
            }))
        },
        &|| false,
    );
    assert_eq!(result, Err(AlignmentError::Numerical));
}
