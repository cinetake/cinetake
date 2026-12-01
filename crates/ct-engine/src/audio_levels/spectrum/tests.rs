use super::*;

#[test]
fn visual_codes_reserve_exact_silence_and_clip_only_the_documented_db_range() {
    assert_eq!(encode(0.0), 0);
    assert_eq!(encode(f64::MIN_POSITIVE), 1);
    assert_eq!(encode(10.0_f64.powf(-96.0 / 20.0)), 1);
    assert_eq!(encode(10.0_f64.powf(-36.0 / 20.0)), 32_768);
    assert_eq!(encode(1.0), 52_428);
    assert_eq!(encode(10.0_f64.powf(24.0 / 20.0)), 65_535);
    assert_eq!(encode(f64::from(f32::MAX)), 65_535);
    let mut bands = SpectrumBands::default();
    bands.0[0][0] = 1;
    bands.0[0][1] = 32_768;
    bands.0[1][31] = 65_535;
    let heights = bands.normalized();
    assert_eq!(heights[0][0], 1.0 / 65_535.0);
    assert!(heights[0][0] > 0.0);
    assert_eq!(heights[0][1], 32_768.0 / 65_535.0);
    assert_eq!(heights[1][31], 1.0);
    assert_eq!(heights[1][0], 0.0);
}

#[test]
fn every_fixed_band_owns_both_edges_without_cross_channel_leakage() {
    let expected_edges = [
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 17, 21, 26, 32, 40, 50, 62, 77, 96, 119, 148,
        184, 228, 284, 352, 437, 543, 674, 836, 1025,
    ];
    for band in 0..32 {
        for bin in [expected_edges[band], expected_edges[band + 1] - 1] {
            for channel in 0..2 {
                let mut amplitudes = [[0.0; ct_audio::spectrum::BINS]; 2];
                amplitudes[channel][bin] = 1.0;
                let mut expected = SpectrumBands::default();
                expected.0[channel][band] = 52_428;
                assert_eq!(
                    SpectrumBands::from_amplitudes(&amplitudes),
                    expected,
                    "channel {channel}, bin {bin}, band {band}"
                );
            }
        }
    }
}

#[test]
fn band_summary_is_maximum_amplitude_not_sum_mean_or_power() {
    let mut amplitudes = [[0.0; ct_audio::spectrum::BINS]; 2];
    amplitudes[0][836] = 1.0;
    let sparse = SpectrumBands::from_amplitudes(&amplitudes);
    amplitudes[0][836..1025].fill(1.0);
    assert_eq!(SpectrumBands::from_amplitudes(&amplitudes), sparse);
    assert_eq!(sparse.0[0][31], 52_428);
    assert_eq!(sparse.0[1], [0; 32]);
}
