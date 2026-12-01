//! Streaming spectrum of canonical 48-kHz interleaved stereo PCM.
//!
//! Every 480 frames, after a complete 2048-frame trailing window exists, emit a
//! periodic-Hann spectrum. The first aligned window is [352, 2400); startup frames
//! before 352 are not padded into a synthetic earlier window. No partial window
//! is flushed. The output is coherent-gain-corrected linear peak amplitude per
//! bin, not power spectral density or band-integrated loudness. Channels never mix.
//!
//! Planning and buffers allocate only at construction. Push validates the entire
//! chunk before changing state or calling the borrowed-output callback. Callback
//! panics are not transactional and must not be used as a retry boundary.

use std::sync::Arc;

use rustfft::{Fft, FftPlanner, num_complex::Complex};

pub const SAMPLE_RATE: u32 = 48_000;
pub const WINDOW_FRAMES: usize = 2048;
pub const HOP_FRAMES: usize = 480;
pub const BINS: usize = WINDOW_FRAMES / 2 + 1;
pub const FIRST_END_FRAME: u64 = (WINDOW_FRAMES.div_ceil(HOP_FRAMES) * HOP_FRAMES) as u64;

#[derive(Debug, Clone, PartialEq)]
pub struct SpectrumFrame {
    /// Exclusive source-frame endpoint of this complete trailing window.
    pub end_frame: u64,
    /// Left/right amplitudes; bin k has frequency k * SAMPLE_RATE / WINDOW_FRAMES.
    /// DC and Nyquist use 1/sum(window); interior bins use 2/sum(window).
    /// Values are not clipped to unity. A borrowed frame is reused after callback.
    pub amplitudes: [[f64; BINS]; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SpectrumError {
    #[error("stereo spectrum input must contain an even number of samples")]
    OddSampleCount,
    #[error("spectrum input requires finite PCM samples")]
    NonFiniteSample,
    #[error("spectrum frame position overflow")]
    PositionOverflow,
}

pub struct SpectrumAnalyzer {
    position: u64,
    /// Next write position; after a full window this is its oldest sample.
    cursor: usize,
    ring: Box<[[f32; 2]; WINDOW_FRAMES]>,
    window: Box<[f64; WINDOW_FRAMES]>,
    window_sum: f64,
    fft: Arc<dyn Fft<f64>>,
    buffer: Box<[Complex<f64>; WINDOW_FRAMES]>,
    scratch: Vec<Complex<f64>>,
    output: Box<SpectrumFrame>,
}

impl Default for SpectrumAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl SpectrumAnalyzer {
    pub fn new() -> Self {
        let window: Box<[f64; WINDOW_FRAMES]> = Box::new(std::array::from_fn(|index| {
            0.5 - 0.5 * (std::f64::consts::TAU * index as f64 / WINDOW_FRAMES as f64).cos()
        }));
        let window_sum = window.iter().sum();
        let fft = FftPlanner::<f64>::new().plan_fft_forward(WINDOW_FRAMES);
        let scratch = vec![Complex::new(0.0, 0.0); fft.get_inplace_scratch_len()];
        Self {
            position: 0,
            cursor: 0,
            ring: Box::new([[0.0; 2]; WINDOW_FRAMES]),
            window,
            window_sum,
            fft,
            buffer: Box::new([Complex::new(0.0, 0.0); WINDOW_FRAMES]),
            scratch,
            output: Box::new(SpectrumFrame {
                end_frame: 0,
                amplitudes: [[0.0; BINS]; 2],
            }),
        }
    }

    pub fn position(&self) -> u64 {
        self.position
    }

    /// The callback may inspect/copy a frame but cannot retain its borrowed data.
    /// Invalid chunks emit nothing and leave all analyzer state unchanged.
    pub fn push(
        &mut self,
        samples: &[f32],
        mut emit: impl FnMut(&SpectrumFrame),
    ) -> Result<(), SpectrumError> {
        if !samples.len().is_multiple_of(2) {
            return Err(SpectrumError::OddSampleCount);
        }
        if samples.iter().any(|sample| !sample.is_finite()) {
            return Err(SpectrumError::NonFiniteSample);
        }
        let frames =
            u64::try_from(samples.len() / 2).map_err(|_| SpectrumError::PositionOverflow)?;
        self.position
            .checked_add(frames)
            .ok_or(SpectrumError::PositionOverflow)?;
        for frame in samples.as_chunks::<2>().0 {
            self.ring[self.cursor] = *frame;
            self.cursor = (self.cursor + 1) % WINDOW_FRAMES;
            self.position += 1;
            if self.position >= FIRST_END_FRAME && self.position.is_multiple_of(HOP_FRAMES as u64) {
                self.transform();
                self.output.end_frame = self.position;
                emit(&self.output);
            }
        }
        Ok(())
    }

    fn transform(&mut self) {
        for channel in 0..2 {
            for (index, value) in self.buffer.iter_mut().enumerate() {
                let sample = self.ring[(self.cursor + index) % WINDOW_FRAMES][channel];
                *value = Complex::new(f64::from(sample) * self.window[index], 0.0);
            }
            self.fft
                .process_with_scratch(&mut self.buffer[..], &mut self.scratch);
            for (bin, amplitude) in self.output.amplitudes[channel].iter_mut().enumerate() {
                let sides = if bin == 0 || bin == WINDOW_FRAMES / 2 {
                    1.0
                } else {
                    2.0
                };
                *amplitude = self.buffer[bin].norm() * (sides / self.window_sum);
            }
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod review_tests;
