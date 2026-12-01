//! Noise removal with a recurrent neural network trained on speech (RNNoise, via the
//! pure-Rust `nnnoiseless` port).

use std::sync::OnceLock;

use nnnoiseless::{DenoiseState, RnnModel};

/// The network's weights, parsed once and shared by every channel of every clip.
fn model() -> &'static RnnModel {
    static MODEL: OnceLock<RnnModel> = OnceLock::new();
    MODEL.get_or_init(RnnModel::default)
}

/// Sample rate the network was trained for.
pub const DENOISE_RATE: u32 = 48_000;

/// The network expects 16-bit sample values.
const PCM_SCALE: f32 = 32_768.0;

/// Stereo noise removal with an adjustable amount.
///
/// Works on blocks of [`Denoiser::FRAME`] frames at [`DENOISE_RATE`]. Each channel has
/// its own network state. The network's output lags its input by one block; the dry
/// signal is delayed to match, so that partial amounts mix without comb filtering.
pub struct Denoiser {
    states: [Box<DenoiseState<'static>>; 2],
    amount: f32,
    /// The previous input block (interleaved), i.e. the dry signal of this output.
    dry: Vec<f32>,
    input: [f32; Self::FRAME],
    output: [f32; Self::FRAME],
}

impl Denoiser {
    /// Frames per block (10 ms at 48 kHz).
    pub const FRAME: usize = DenoiseState::FRAME_SIZE;
    /// Delay of the output in frames.
    pub const LATENCY: usize = Self::FRAME;

    /// `amount`: 0 = unchanged ..= 1 = fully denoised.
    pub fn new(amount: f32) -> Self {
        Self {
            states: [
                DenoiseState::with_model(model()),
                DenoiseState::with_model(model()),
            ],
            amount: amount.clamp(0.0, 1.0),
            dry: vec![0.0; Self::FRAME * 2],
            input: [0.0; Self::FRAME],
            output: [0.0; Self::FRAME],
        }
    }

    pub fn set_amount(&mut self, amount: f32) {
        self.amount = amount.clamp(0.0, 1.0);
    }

    /// Denoises one block of exactly [`Self::FRAME`] interleaved stereo frames in place.
    pub fn process_block(&mut self, block: &mut [f32]) {
        debug_assert_eq!(block.len(), Self::FRAME * 2);
        let wet = self.amount;
        for (channel, state) in self.states.iter_mut().enumerate() {
            for (i, sample) in self.input.iter_mut().enumerate() {
                *sample = block[i * 2 + channel] * PCM_SCALE;
            }
            state.process_frame(&mut self.output, &self.input);
            for (i, out) in self.output.iter().enumerate() {
                let index = i * 2 + channel;
                let dry = self.dry[index];
                self.dry[index] = block[index];
                block[index] = dry + (out / PCM_SCALE - dry) * wet;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic white noise in -1..1 (xorshift).
    fn noise(seed: u32) -> impl FnMut() -> f32 {
        let mut x = seed;
        move || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as f32 / u32::MAX as f32 * 2.0 - 1.0
        }
    }

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32).sqrt()
    }

    /// Runs `seconds` of mono `signal` (duplicated to stereo) through a denoiser and
    /// returns the left channel, shifted back by the latency.
    fn run(amount: f32, frames: usize, mut signal: impl FnMut(usize) -> f32) -> Vec<f32> {
        let mut denoiser = Denoiser::new(amount);
        let mut out = Vec::new();
        let blocks = frames.div_ceil(Denoiser::FRAME) + 1;
        for b in 0..blocks {
            let mut block: Vec<f32> = (0..Denoiser::FRAME)
                .flat_map(|i| {
                    let s = signal(b * Denoiser::FRAME + i);
                    [s, s]
                })
                .collect();
            denoiser.process_block(&mut block);
            out.extend(block.iter().step_by(2));
        }
        out.drain(..Denoiser::LATENCY);
        out.truncate(frames);
        out
    }

    #[test]
    fn zero_amount_passes_the_signal_through() {
        let mut n = noise(7);
        let input: Vec<f32> = (0..4800).map(|_| n() * 0.5).collect();
        let out = run(0.0, input.len(), |i| input.get(i).copied().unwrap_or(0.0));
        assert_eq!(out, input);
    }

    #[test]
    fn removes_noise_and_keeps_the_tone() {
        // Steady hiss with a tone (a stand-in for a voice) in the second half.
        let rate = DENOISE_RATE as f32;
        let frames = DENOISE_RATE as usize * 4;
        let mut n = noise(1);
        let hiss: Vec<f32> = (0..frames).map(|_| n() * 0.03).collect();
        let tone = |i: usize| {
            if i >= frames / 2 {
                0.3 * (i as f32 * 220.0 * std::f32::consts::TAU / rate).sin()
            } else {
                0.0
            }
        };
        let out = run(1.0, frames, |i| {
            hiss.get(i).copied().unwrap_or(0.0) + tone(i)
        });
        // Noise only (after the network adapted): lowered by more than 10 dB.
        let before = rms(&hiss[DENOISE_RATE as usize..frames / 2]);
        let after = rms(&out[DENOISE_RATE as usize..frames / 2]);
        assert!(after < before * 0.3, "noise rms {after} (was {before})");
        // With the tone: most of its level remains and it stays in time.
        let start = frames / 2 + DENOISE_RATE as usize / 2;
        let tone_rms = rms(&(start..frames).map(tone).collect::<Vec<_>>());
        let kept = rms(&out[start..frames]);
        assert!(kept > tone_rms * 0.5, "tone rms {kept} (was {tone_rms})");
        let correlation = |lag: usize| -> f32 {
            (start..frames - 64)
                .map(|i| out[i + lag] * tone(i))
                .sum::<f32>()
        };
        let best = (0..40).max_by(|a, b| correlation(*a).total_cmp(&correlation(*b)));
        assert_eq!(best, Some(0), "no delay after latency compensation");
    }
}
