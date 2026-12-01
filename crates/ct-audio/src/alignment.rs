//! Bounded offset analysis of two already decoded 16-kHz mono crops.
//!
//! A positive lag means `reference[k]` matches `target[k + lag]`. This module
//! neither decodes files nor changes clocks, clips, gain, polarity or history.
//! Zero padding is used only for linear convolution, never as overlap evidence.

use std::ops::RangeInclusive;

use rustfft::{FftPlanner, num_complex::Complex};

pub const SAMPLE_RATE: usize = 16_000;
pub const MIN_OVERLAP_FRAMES: usize = 3 * SAMPLE_RATE;
pub const MAX_FRAMES: usize = 60 * SAMPLE_RATE;
const MAX_FFT: usize = 1 << 21;
const RMS_MIN: f64 = 0.0001;
const SIMILARITY_MIN: f64 = 0.80;
const MARGIN_MIN: f64 = 0.15;
const TIE_EPSILON: f64 = 1e-9;
const NEIGHBOR_FRAMES: u64 = 80;
const POLL_FRAMES: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Estimate {
    pub lag_samples: i64,
    /// Display magnitude; ranking uses the unclamped computed value.
    pub similarity: f64,
    pub signed_correlation: f64,
    pub competitor: f64,
    /// Unclamped best-minus-competitor difference, evaluated in that order.
    pub margin: f64,
    pub reference_overlap_start: usize,
    pub reference_overlap_end: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AlignmentError {
    #[error("audio alignment was cancelled")]
    Cancelled,
    #[error("audio alignment requires nonempty crops of at most 60 seconds")]
    Input,
    #[error("audio alignment requires at least three seconds on each side")]
    TooShort,
    #[error("audio alignment workspace could not be allocated")]
    Resource,
    #[error("audio alignment requires finite samples and intermediate values")]
    NonFinite,
    #[error("audio alignment encountered unreliable numerical values")]
    Numerical,
    #[error("audio alignment found no overlap with sufficient varying energy")]
    LowEnergy,
    #[error("audio alignment has ambiguous or insufficient competing offsets")]
    Ambiguous,
    #[error("audio alignment similarity is too low")]
    LowSimilarity,
    #[error("audio alignment does not sufficiently exceed other offsets")]
    LowMargin,
}

/// Estimates one offset without changing either input. These are the existing
/// decoder's mono f32 samples, not an assumed stereo average or quantized PCM16.
///
/// Cancellation is polled around FFT calls and during linear work. A synchronous
/// FFT/planner/allocation call itself is not interrupted. Explicit data vectors
/// are bounded; library planner storage and process RSS are not bounded here.
pub fn estimate(
    reference: &[f32],
    target: &[f32],
    cancelled: &dyn Fn() -> bool,
) -> Result<Estimate, AlignmentError> {
    check_cancelled(cancelled)?;
    if reference.is_empty()
        || target.is_empty()
        || reference.len() > MAX_FRAMES
        || target.len() > MAX_FRAMES
    {
        return Err(AlignmentError::Input);
    }
    if reference.len() < MIN_OVERLAP_FRAMES || target.len() < MIN_OVERLAP_FRAMES {
        return Err(AlignmentError::TooShort);
    }
    let correlation = Correlation::new(reference, target, cancelled)?;
    let first = MIN_OVERLAP_FRAMES as i64 - reference.len() as i64;
    let last = target.len() as i64 - MIN_OVERLAP_FRAMES as i64;
    select_estimate(
        first..=last,
        |lag| correlation.at(lag, MIN_OVERLAP_FRAMES),
        cancelled,
    )
}

fn check_cancelled(cancelled: &dyn Fn() -> bool) -> Result<(), AlignmentError> {
    if cancelled() {
        Err(AlignmentError::Cancelled)
    } else {
        Ok(())
    }
}

fn poll(index: usize, cancelled: &dyn Fn() -> bool) -> Result<(), AlignmentError> {
    if index.is_multiple_of(POLL_FRAMES) {
        check_cancelled(cancelled)?;
    }
    Ok(())
}

fn zeros<T: Clone + Default>(len: usize) -> Result<Vec<T>, AlignmentError> {
    len.checked_mul(std::mem::size_of::<T>())
        .ok_or(AlignmentError::Resource)?;
    let mut result = Vec::new();
    result
        .try_reserve_exact(len)
        .map_err(|_| AlignmentError::Resource)?;
    result.resize(len, T::default());
    Ok(result)
}

#[derive(Default)]
struct Sum {
    value: f64,
    correction: f64,
}

impl Sum {
    fn push(&mut self, value: f64) -> f64 {
        let next = self.value + value;
        self.correction += if self.value.abs() >= value.abs() {
            (self.value - next) + value
        } else {
            (value - next) + self.value
        };
        self.value = next;
        self.value + self.correction
    }
}

#[derive(Clone, Copy)]
struct Conditioning {
    mean: f64,
    scale: f64,
}

impl Conditioning {
    fn new(input: &[f32], cancelled: &dyn Fn() -> bool) -> Result<Self, AlignmentError> {
        let mut sum = Sum::default();
        let mut total = 0.0;
        for (index, &sample) in input.iter().enumerate() {
            poll(index, cancelled)?;
            if !sample.is_finite() {
                return Err(AlignmentError::NonFinite);
            }
            total = sum.push(f64::from(sample));
        }
        let mean = total / input.len() as f64;
        let mut scale = 0.0_f64;
        for (index, &sample) in input.iter().enumerate() {
            poll(index, cancelled)?;
            scale = scale.max((f64::from(sample) - mean).abs());
        }
        if !mean.is_finite() || !scale.is_finite() {
            return Err(AlignmentError::NonFinite);
        }
        Ok(Self { mean, scale })
    }

    fn sample(self, value: f32) -> f64 {
        (f64::from(value) - self.mean) / self.scale
    }
}

struct Prefix {
    sums: Vec<f64>,
    squares: Vec<f64>,
    scale: f64,
}

impl Prefix {
    fn populate(
        input: &[f32],
        conditioning: Conditioning,
        buffer: &mut [Complex<f64>],
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, AlignmentError> {
        let length = input.len().checked_add(1).ok_or(AlignmentError::Resource)?;
        let mut sums = zeros(length)?;
        let mut squares = zeros(length)?;
        let mut sum = Sum::default();
        let mut square_sum = Sum::default();
        for (index, &sample) in input.iter().enumerate() {
            poll(index, cancelled)?;
            let value = conditioning.sample(sample);
            let total = sum.push(value);
            let energy = square_sum.push(value * value);
            if !value.is_finite() || !total.is_finite() || !energy.is_finite() {
                return Err(AlignmentError::NonFinite);
            }
            buffer[index] = Complex::new(value, 0.0);
            sums[index + 1] = total;
            squares[index + 1] = energy;
        }
        Ok(Self {
            sums,
            squares,
            scale: conditioning.scale,
        })
    }

    fn moments(&self, start: usize, end: usize) -> Result<Moments, AlignmentError> {
        let count = (end - start) as f64;
        let sum = self.sums[end] - self.sums[start];
        let energy = self.squares[end] - self.squares[start];
        let variance = energy - sum * (sum / count);
        if !sum.is_finite() || !energy.is_finite() || !variance.is_finite() {
            return Err(AlignmentError::NonFinite);
        }
        // A constant stretch (digital silence at a crop edge) has no variance, but
        // the difference of rounded prefix values leaves a few ulps of either sign.
        // Within that rounding bound, and when even the bound stays below the RMS
        // gate, the window is constant: it reads as zero and is skipped like any
        // quiet window. Anything else may hide a competing peak, so it still refuses
        // the whole analysis instead of being clamped.
        let tolerance = 8.0
            * f64::EPSILON
            * (self.squares[end].abs()
                + self.squares[start].abs()
                + (self.sums[end].abs() + self.sums[start].abs() + sum.abs()) * sum.abs() / count);
        if energy < 0.0 || variance < 0.0 {
            let rounding = energy >= -tolerance && variance >= -tolerance;
            let gated = (tolerance / count).sqrt() * self.scale < RMS_MIN;
            if !(rounding && gated) {
                return Err(AlignmentError::Numerical);
            }
        }
        let variance = variance.max(0.0);
        let rms = (variance / count).sqrt() * self.scale;
        if !rms.is_finite() {
            return Err(AlignmentError::NonFinite);
        }
        Ok(Moments { sum, variance, rms })
    }
}

struct Moments {
    sum: f64,
    variance: f64,
    rms: f64,
}

struct Correlation {
    reference: Prefix,
    target: Prefix,
    values: Vec<Complex<f64>>,
    reference_len: usize,
    target_len: usize,
}

impl Correlation {
    fn new(
        reference: &[f32],
        target: &[f32],
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, AlignmentError> {
        // Validate both full inputs even if the first is constant.
        let reference_conditioning = Conditioning::new(reference, cancelled)?;
        let target_conditioning = Conditioning::new(target, cancelled)?;
        if reference_conditioning.scale == 0.0 || target_conditioning.scale == 0.0 {
            return Err(AlignmentError::LowEnergy);
        }
        let required = reference
            .len()
            .checked_add(target.len())
            .and_then(|length| length.checked_sub(1))
            .ok_or(AlignmentError::Resource)?;
        let length = required
            .checked_next_power_of_two()
            .filter(|&length| length <= MAX_FFT)
            .ok_or(AlignmentError::Resource)?;
        let mut reference_values = zeros(length)?;
        let mut target_values = zeros(length)?;
        let reference_prefix = Prefix::populate(
            reference,
            reference_conditioning,
            &mut reference_values,
            cancelled,
        )?;
        let target_prefix =
            Prefix::populate(target, target_conditioning, &mut target_values, cancelled)?;

        check_cancelled(cancelled)?;
        let mut planner = FftPlanner::<f64>::new();
        let forward = planner.plan_fft_forward(length);
        check_cancelled(cancelled)?;
        let inverse = planner.plan_fft_inverse(length);
        drop(planner);
        check_cancelled(cancelled)?;
        let scratch_len = forward
            .get_inplace_scratch_len()
            .max(inverse.get_inplace_scratch_len());
        // The generic API does not promise scratch <= transform length.
        if scratch_len > MAX_FFT {
            return Err(AlignmentError::Resource);
        }
        let mut scratch = zeros(scratch_len)?;
        check_cancelled(cancelled)?;
        forward.process_with_scratch(&mut reference_values, &mut scratch);
        check_cancelled(cancelled)?;
        forward.process_with_scratch(&mut target_values, &mut scratch);
        check_cancelled(cancelled)?;
        for (index, (left, right)) in reference_values.iter_mut().zip(&target_values).enumerate() {
            poll(index, cancelled)?;
            if !left.re.is_finite()
                || !left.im.is_finite()
                || !right.re.is_finite()
                || !right.im.is_finite()
            {
                return Err(AlignmentError::NonFinite);
            }
            *left = left.conj() * right;
            if !left.re.is_finite() || !left.im.is_finite() {
                return Err(AlignmentError::NonFinite);
            }
        }
        drop(target_values);
        check_cancelled(cancelled)?;
        inverse.process_with_scratch(&mut reference_values, &mut scratch);
        check_cancelled(cancelled)?;
        for (index, value) in reference_values.iter_mut().enumerate() {
            poll(index, cancelled)?;
            *value /= length as f64;
            if !value.re.is_finite() || !value.im.is_finite() {
                return Err(AlignmentError::NonFinite);
            }
        }
        Ok(Self {
            reference: reference_prefix,
            target: target_prefix,
            values: reference_values,
            reference_len: reference.len(),
            target_len: target.len(),
        })
    }

    fn at(&self, lag: i64, minimum: usize) -> Result<Option<Scored>, AlignmentError> {
        let start = (-lag).max(0);
        let end = (self.reference_len as i64).min(self.target_len as i64 - lag);
        if end <= start || end - start < minimum as i64 {
            return Ok(None);
        }
        let reference_start = start as usize;
        let reference_end = end as usize;
        let target_start = (start + lag) as usize;
        let target_end = (end + lag) as usize;
        let r = self.reference.moments(reference_start, reference_end)?;
        let t = self.target.moments(target_start, target_end)?;
        if r.variance == 0.0 || t.variance == 0.0 || r.rms < RMS_MIN || t.rms < RMS_MIN {
            return Ok(None);
        }
        let index = if lag < 0 {
            (self.values.len() as i64 + lag) as usize
        } else {
            lag as usize
        };
        let count = (end - start) as f64;
        let covariance = self.values[index].re - r.sum * (t.sum / count);
        let correlation = covariance / (r.variance.sqrt() * t.variance.sqrt());
        if !covariance.is_finite() || !correlation.is_finite() {
            return Err(AlignmentError::NonFinite);
        }
        if correlation.abs() > 1.0 + TIE_EPSILON {
            return Err(AlignmentError::Numerical);
        }
        Ok(Some(Scored {
            lag,
            correlation,
            start: reference_start,
            end: reference_end,
        }))
    }
}

#[derive(Clone, Copy)]
struct Scored {
    lag: i64,
    correlation: f64,
    start: usize,
    end: usize,
}

fn select_estimate(
    lags: RangeInclusive<i64>,
    mut evaluate: impl FnMut(i64) -> Result<Option<Scored>, AlignmentError>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Estimate, AlignmentError> {
    let mut best: Option<Scored> = None;
    for (index, lag) in lags.clone().enumerate() {
        poll(index, cancelled)?;
        if let Some(score) = evaluate(lag)?
            && best.is_none_or(|current| score.correlation.abs() > current.correlation.abs())
        {
            best = Some(score);
        }
    }
    let best = best.ok_or(AlignmentError::LowEnergy)?;
    let similarity = best.correlation.abs();
    let mut tied = false;
    let mut competitor: Option<f64> = None;
    for (index, lag) in lags.enumerate() {
        poll(index, cancelled)?;
        if let Some(score) = evaluate(lag)? {
            let magnitude = score.correlation.abs();
            if lag != best.lag && (similarity - magnitude).abs() <= TIE_EPSILON {
                tied = true;
            }
            if lag.abs_diff(best.lag) > NEIGHBOR_FRAMES {
                competitor = Some(competitor.map_or(magnitude, |value| value.max(magnitude)));
            }
        }
    }
    check_cancelled(cancelled)?;
    if tied {
        return Err(AlignmentError::Ambiguous);
    }
    let competitor = competitor.ok_or(AlignmentError::Ambiguous)?;
    if similarity < SIMILARITY_MIN {
        return Err(AlignmentError::LowSimilarity);
    }
    let margin = similarity - competitor;
    if margin < MARGIN_MIN {
        return Err(AlignmentError::LowMargin);
    }
    Ok(Estimate {
        lag_samples: best.lag,
        similarity: similarity.min(1.0),
        signed_correlation: best.correlation.clamp(-1.0, 1.0),
        competitor: competitor.min(1.0),
        margin,
        reference_overlap_start: best.start,
        reference_overlap_end: best.end,
    })
}

#[cfg(test)]
mod tests;
