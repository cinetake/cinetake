//! Analyze a group's raw mix through the same background queue and noise meter as files.

use crate::audio_analysis::{AudioAnalysis, Measurement, Shaping};
use crate::mixer::OfflineMixer;
use ct_audio::dsp::{DENOISE_RATE, EffectChain, Loudness};
use ct_model::{Project, Time};
use std::sync::Arc;

pub(crate) fn measure(
    project: Arc<Project>,
    range: (Time, Time),
    noise: Option<u32>,
    shaping: Shaping,
    analysis: AudioAnalysis,
) -> Loudness {
    let rate = DENOISE_RATE;
    let mut mixer = OfflineMixer::new(project, rate).with_analysis(analysis);
    let mut meter = Measurement::new(noise.map(f32::from_bits), shaping);
    let mut position = range.0.to_samples(rate);
    let end = range.1.to_samples(rate);
    let mut buffer = vec![0.0; EffectChain::BLOCK * 2];
    while position < end {
        let count = (end - position).min(EffectChain::BLOCK as i64) as usize;
        // Group boundaries introduce no extra master limiter.
        mixer.mix(position, &mut buffer[..count * 2]);
        meter.add(&buffer[..count * 2]);
        position += count as i64;
    }
    meter.finish()
}
