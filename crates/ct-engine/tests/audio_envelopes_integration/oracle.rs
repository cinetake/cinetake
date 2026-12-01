//! Independent reductions over actual PCM, never the production envelope helper.

use ct_engine::audio_levels::{EnvelopeWindow, StereoEnvelope, WINDOW_BUCKETS};

use super::support::{BUCKET, near};

pub fn envelopes(pcm: &[f32]) -> Vec<StereoEnvelope> {
    assert!(pcm.len().is_multiple_of(BUCKET * 2));
    pcm.as_chunks::<{ BUCKET * 2 }>()
        .0
        .iter()
        .map(|bucket| {
            let mut result = StereoEnvelope {
                min: [f32::INFINITY; 2],
                max: [f32::NEG_INFINITY; 2],
            };
            for stereo in bucket.as_chunks::<2>().0 {
                for (channel, &sample) in stereo.iter().enumerate() {
                    assert!(sample.is_finite());
                    result.min[channel] = result.min[channel].min(sample);
                    result.max[channel] = result.max[channel].max(sample);
                }
            }
            result
        })
        .collect()
}

pub fn reference_window(buckets: &[StereoEnvelope], count: usize) -> EnvelopeWindow {
    assert!(count <= buckets.len());
    let mut result = [StereoEnvelope::default(); WINDOW_BUCKETS];
    let from = count.saturating_sub(WINDOW_BUCKETS);
    let retained = count - from;
    result[WINDOW_BUCKETS - retained..].copy_from_slice(&buckets[from..count]);
    result
}

pub fn assert_envelope(actual: StereoEnvelope, expected: StereoEnvelope, context: &str) {
    near(actual.min, expected.min, context);
    near(actual.max, expected.max, context);
}

pub fn assert_window(actual: &EnvelopeWindow, expected: &EnvelopeWindow, context: &str) {
    for (index, (actual, expected)) in actual.iter().zip(expected).enumerate() {
        assert_envelope(
            *actual,
            *expected,
            &format!("{context}, window slot {index}"),
        );
    }
}
