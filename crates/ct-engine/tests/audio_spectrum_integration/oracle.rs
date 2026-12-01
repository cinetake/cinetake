//! Independent retention reduction over the already-tested raw spectrum primitive.
use ct_audio::spectrum::SpectrumAnalyzer;
use ct_engine::audio_levels::{SpectrumBands, SpectrumSnapshot};

use super::{envelope_oracle, support::BUCKET};

// This frozen contract is intentionally not imported from production mapping.
const EDGES: [usize; 33] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 17, 21, 26, 32, 40, 50, 62, 77, 96, 119, 148, 184,
    228, 284, 352, 437, 543, 674, 836, 1025,
];

fn quantize(amplitude: f64) -> u16 {
    if amplitude == 0.0 {
        return 0;
    }
    let db = 20.0 * amplitude.log10();
    if db <= -96.0 {
        1
    } else if db >= 24.0 {
        u16::MAX
    } else {
        1 + (((db + 96.0) / 120.0) * 65_534.0).round() as u16
    }
}

pub fn expected(pcm: &[f32]) -> Vec<SpectrumSnapshot> {
    let envelopes = envelope_oracle::envelopes(pcm);
    let mut result: Vec<_> = (1..=envelopes.len())
        .map(|count| SpectrumSnapshot {
            window: envelope_oracle::reference_window(&envelopes, count),
            bands: None,
        })
        .collect();
    let mut analyzer = SpectrumAnalyzer::new();
    for chunk in pcm.chunks(137 * 2) {
        analyzer
            .push(chunk, |frame| {
                let codes = std::array::from_fn(|channel| {
                    std::array::from_fn(|band| {
                        let peak = frame.amplitudes[channel][EDGES[band]..EDGES[band + 1]]
                            .iter()
                            .copied()
                            .fold(0.0_f64, f64::max);
                        quantize(peak)
                    })
                });
                result[frame.end_frame as usize / BUCKET - 1].bands = Some(SpectrumBands(codes));
            })
            .unwrap();
    }
    result
}

pub fn assert_snapshot(actual: &SpectrumSnapshot, expected: &SpectrumSnapshot, context: &str) {
    envelope_oracle::assert_window(&actual.window, &expected.window, context);
    match (actual.bands, expected.bands) {
        (None, None) => {}
        (Some(actual), Some(expected)) => {
            for channel in 0..2 {
                for band in 0..32 {
                    assert!(
                        actual.0[channel][band].abs_diff(expected.0[channel][band]) <= 2,
                        "{context}, channel {channel}, band {band}: {} != {}",
                        actual.0[channel][band],
                        expected.0[channel][band]
                    );
                }
            }
        }
        _ => panic!("{context}: warm-up readiness differs"),
    }
}
