//! Audio effects (pure DSP on interleaved stereo `f32`).
//!
//! The mixer first maps a clip's source channels ([`map_channels`]). Its effects then
//! run in the order of [`ct_model::audio::AudioEffects`]: noise removal, the voice
//! equalizer (high-pass and tone bands), the static gain of leveling or normalization,
//! compressor, limiter. Cleanup and tone come before the level and the dynamics, so
//! leveling measures the sound the compressor and limiter then work on. The timeline
//! mixer then applies the volume envelope, fades, track volume and ducking, and
//! finally a limiter ([`master_limiter`]) against overloads.
//!
//! A clip at another speed or pitch is retimed after its effects ([`SpeedShift`]:
//! time stretching with [`Wsola`], pitch with [`SincResampler`]), so the effects and
//! the loudness measurement work on the media as recorded.
//!
//! Every processor keeps its state across calls and works sample by sample (or in
//! fixed blocks counted from the start of the stream), so the result never depends
//! on how a stream is cut into chunks.

pub mod channels;
pub mod denoise;
pub mod ducking;
pub mod dynamics;
pub mod equalizer;
pub mod fade;
pub mod loudness;
pub mod resample;
pub mod speed;
pub mod stretch;

use ct_model::audio::{AudioEffects, db_to_gain};

pub use channels::map_channels;
pub use denoise::{DENOISE_RATE, Denoiser};
pub use ducking::{Ducker, KeyDetector};
pub use dynamics::{Compressor, Limiter};
pub use equalizer::Equalizer;
pub use fade::{clip_gain, fade_gain};
pub use loudness::{Loudness, LoudnessMeter};
pub use resample::SincResampler;
pub use speed::{ShiftParams, SpeedShift};
pub use stretch::Wsola;

/// Length of the ramp when the static gain changes while playing (a measurement that
/// finished in the background).
const GAIN_RAMP_MS: f32 = 50.0;

/// Master safety against overloads (e.g. many loud clips at once): a look-ahead
/// limiter at full scale. Everything up to 0 dBFS passes unchanged, so normalizing to
/// 0 dB or a mastered track peaking just below full scale stays as it is; only real
/// overloads are lowered, smoothly instead of clipping. Its output lags its input by
/// [`Limiter::latency`] frames.
pub fn master_limiter(rate: u32) -> Limiter {
    Limiter::new(
        &ct_model::audio::Limiter {
            ceiling_db: 0.0,
            release_ms: 80.0,
        },
        rate,
    )
}

/// Cubic (Catmull-Rom) interpolation between `p1` (at `t` = 0) and `p2` (at `t` = 1).
pub fn catmull_rom(p0: f32, p1: f32, p2: f32, p3: f32, t: f32) -> f32 {
    let a = -0.5 * p0 + 1.5 * p1 - 1.5 * p2 + 0.5 * p3;
    let b = p0 - 2.5 * p1 + 2.0 * p2 - 0.5 * p3;
    let c = -0.5 * p0 + 0.5 * p2;
    ((a * t + b) * t + c) * t + p1
}

/// A gain that glides to a new value instead of jumping.
#[derive(Debug, Clone)]
struct GainRamp {
    current: f32,
    target: f32,
    step: f32,
    ramp: f32,
}

impl GainRamp {
    fn new(gain: f32, rate: u32) -> Self {
        Self {
            current: gain,
            target: gain,
            step: 0.0,
            ramp: (GAIN_RAMP_MS * 0.001 * rate as f32).max(1.0),
        }
    }

    fn set(&mut self, gain: f32) {
        self.target = gain;
        self.step = (gain - self.current) / self.ramp;
    }

    /// Frames until the gain has reached its target (0 once it is there).
    fn remaining(&self) -> usize {
        if self.current == self.target {
            0
        } else if self.step == 0.0 {
            1
        } else {
            // One more for rounding: the last step snaps to the target.
            ((self.target - self.current) / self.step).ceil() as usize + 1
        }
    }

    fn process(&mut self, frames: &mut [f32]) {
        if self.current == self.target {
            if self.current != 1.0 {
                for s in frames.iter_mut() {
                    *s *= self.current;
                }
            }
            return;
        }
        for frame in frames.as_chunks_mut::<2>().0 {
            let next = self.current + self.step;
            self.current = if (self.step > 0.0 && next >= self.target)
                || (self.step <= 0.0 && next <= self.target)
            {
                self.target
            } else {
                next
            };
            frame[0] *= self.current;
            frame[1] *= self.current;
        }
    }
}

/// The effects of one clip, run on blocks of [`EffectChain::BLOCK`] frames.
pub struct EffectChain {
    rate: u32,
    denoiser: Option<Denoiser>,
    equalizer: Option<Equalizer>,
    gain: GainRamp,
    compressor: Option<Compressor>,
    limiter: Option<Limiter>,
}

impl EffectChain {
    /// Frames per call of [`Self::process_block`] (the noise removal's block size).
    pub const BLOCK: usize = Denoiser::FRAME;

    /// Whether the effects change the sound at all (otherwise no chain is needed).
    pub fn is_needed(effects: &AudioEffects) -> bool {
        effects.noise_removal.is_some_and(|n| n.amount > 0.0)
            || effects.equalizer.is_some()
            || Self::needs_analysis(effects)
            || effects.compressor.is_some()
            || effects.limiter.is_some()
    }

    /// Whether the effects need the clip's loudness (leveling, normalization).
    pub fn needs_analysis(effects: &AudioEffects) -> bool {
        effects.leveling.is_some() || effects.normalize.is_some()
    }

    /// Sample rate the chain must run at for clips mixed at `output_rate`: the noise
    /// removal only works at 48 kHz.
    pub fn processing_rate(effects: &AudioEffects, output_rate: u32) -> u32 {
        if effects.noise_removal.is_some_and(|n| n.amount > 0.0) {
            DENOISE_RATE
        } else {
            output_rate
        }
    }

    /// A chain at `rate` (see [`Self::processing_rate`]); `gain_db` is the static gain
    /// of leveling or normalization if already known.
    pub fn new(effects: &AudioEffects, rate: u32, gain_db: Option<f32>) -> Self {
        Self {
            rate,
            denoiser: effects
                .noise_removal
                .filter(|n| n.amount > 0.0)
                .map(|n| Denoiser::new(n.amount)),
            equalizer: effects.equalizer.map(|e| Equalizer::new(&e, rate)),
            gain: GainRamp::new(gain_db.map_or(1.0, db_to_gain), rate),
            compressor: effects.compressor.map(|c| Compressor::new(&c, rate)),
            limiter: effects.limiter.map(|l| Limiter::new(&l, rate)),
        }
    }

    /// Delay of the output in frames.
    pub fn latency(&self) -> usize {
        self.denoiser.as_ref().map_or(0, |_| Denoiser::LATENCY)
            + self.limiter.as_ref().map_or(0, Limiter::latency)
    }

    /// Takes over changed settings while keeping the processors' states, so that
    /// adjusting an effect during playback does not interrupt it. Returns `false` when
    /// an effect was added or removed: then a new chain is needed (its latency may
    /// differ). The static gain is set separately ([`Self::set_gain_db`]).
    pub fn update(&mut self, effects: &AudioEffects) -> bool {
        let denoise = effects.noise_removal.filter(|n| n.amount > 0.0);
        if denoise.is_some() != self.denoiser.is_some()
            || effects.equalizer.is_some() != self.equalizer.is_some()
            || effects.compressor.is_some() != self.compressor.is_some()
            || effects.limiter.is_some() != self.limiter.is_some()
        {
            return false;
        }
        if let (Some(denoiser), Some(settings)) = (&mut self.denoiser, denoise) {
            denoiser.set_amount(settings.amount);
        }
        if let (Some(equalizer), Some(settings)) = (&mut self.equalizer, &effects.equalizer) {
            equalizer.set(settings);
        }
        if let (Some(compressor), Some(settings)) = (&mut self.compressor, &effects.compressor) {
            compressor.set(settings, self.rate);
        }
        if let (Some(limiter), Some(settings)) = (&mut self.limiter, &effects.limiter) {
            limiter.set(settings, self.rate);
        }
        true
    }

    /// Changes the static gain (gliding over 50 ms).
    pub fn set_gain_db(&mut self, gain_db: f32) {
        self.gain.set(db_to_gain(gain_db));
    }

    /// Frames the static gain still glides before it has the value last set (0 once
    /// it is there).
    pub fn gain_ramp_frames(&self) -> usize {
        self.gain.remaining()
    }

    /// The static gain last set (linear; it may still be gliding there).
    pub fn gain(&self) -> f32 {
        self.gain.target
    }

    /// Processes exactly [`Self::BLOCK`] interleaved stereo frames in place.
    pub fn process_block(&mut self, block: &mut [f32]) {
        debug_assert_eq!(block.len(), Self::BLOCK * 2);
        if let Some(denoiser) = &mut self.denoiser {
            denoiser.process_block(block);
        }
        if let Some(equalizer) = &mut self.equalizer {
            equalizer.process(block);
        }
        self.gain.process(block);
        if let Some(compressor) = &mut self.compressor {
            compressor.process(block);
        }
        if let Some(limiter) = &mut self.limiter {
            limiter.process(block);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_model::audio::{Leveling, Limiter as LimiterSettings, NoiseRemoval};

    #[test]
    fn master_limiter_passes_full_scale_unchanged() {
        let mut limiter = master_limiter(48_000);
        let latency = limiter.latency();
        // Peaks at 0 and -0.1 dBFS pass bit-exact (delayed by the latency).
        let input: Vec<f32> = (0..4_800)
            .flat_map(|i| {
                let s = (i as f32 * 0.05).sin();
                [s, s * 0.989]
            })
            .collect();
        let mut out = input.clone();
        limiter.process(&mut out);
        assert_eq!(out[latency * 2..], input[..input.len() - latency * 2]);
        // Overloads are lowered to full scale.
        let mut loud: Vec<f32> = input.iter().map(|s| s * 2.0).collect();
        limiter.process(&mut loud);
        let peak = loud[latency * 2..]
            .iter()
            .fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak <= 1.0 && peak > 0.99, "peak {peak}");
    }

    #[test]
    fn catmull_rom_interpolates_lines_exactly() {
        assert_eq!(catmull_rom(0.0, 1.0, 2.0, 3.0, 0.0), 1.0);
        assert_eq!(catmull_rom(0.0, 1.0, 2.0, 3.0, 1.0), 2.0);
        assert!((catmull_rom(0.0, 1.0, 2.0, 3.0, 0.25) - 1.25).abs() < 1e-6);
        // A parabola is reproduced exactly too: x² at 1.5 between 1 and 4.
        assert!((catmull_rom(0.0, 1.0, 4.0, 9.0, 0.5) - 2.25).abs() < 1e-6);
    }

    #[test]
    fn gain_ramp_glides_to_the_target() {
        let mut ramp = GainRamp::new(1.0, 1000);
        ramp.set(0.5);
        // 50 ms at 1 kHz = 50 frames.
        let mut frames = vec![1.0f32; 200];
        ramp.process(&mut frames);
        assert!((frames[0] - 0.99).abs() < 1e-6);
        assert!((frames[48] - 0.75).abs() < 1e-5);
        assert!((frames[98] - 0.5).abs() < 1e-5);
        assert_eq!(frames[199], 0.5);
    }

    #[test]
    fn chain_latency_and_rate() {
        let mut effects = AudioEffects::default();
        assert!(!EffectChain::is_needed(&effects));
        assert_eq!(EffectChain::processing_rate(&effects, 44_100), 44_100);
        effects.leveling = Some(Leveling::default());
        assert!(EffectChain::is_needed(&effects));
        assert!(EffectChain::needs_analysis(&effects));
        effects.noise_removal = Some(NoiseRemoval { amount: 0.5 });
        effects.limiter = Some(LimiterSettings::default());
        assert_eq!(EffectChain::processing_rate(&effects, 44_100), 48_000);
        let chain = EffectChain::new(&effects, 48_000, None);
        assert_eq!(chain.latency(), 480 + 239);
    }

    #[test]
    fn settings_change_in_place_until_effects_come_or_go() {
        let mut effects = AudioEffects {
            compressor: Some(Default::default()),
            ..Default::default()
        };
        let mut chain = EffectChain::new(&effects, 48_000, None);
        effects.compressor = Some(ct_model::audio::Compressor {
            threshold_db: -30.0,
            ..Default::default()
        });
        assert!(chain.update(&effects));
        effects.leveling = Some(Leveling::default());
        assert!(chain.update(&effects), "the static gain always exists");
        effects.limiter = Some(LimiterSettings::default());
        assert!(!chain.update(&effects));
    }

    #[test]
    fn static_gain_is_applied() {
        let effects = AudioEffects {
            leveling: Some(Leveling::default()),
            ..Default::default()
        };
        let mut chain = EffectChain::new(&effects, 48_000, Some(-6.0));
        let mut block = vec![0.5f32; EffectChain::BLOCK * 2];
        chain.process_block(&mut block);
        assert!((block[0] - 0.5 * db_to_gain(-6.0)).abs() < 1e-6);
    }
}
