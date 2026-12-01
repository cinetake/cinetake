//! Dynamics processors: compressor and look-ahead limiter. Both work on interleaved
//! stereo and react to the louder channel, so the stereo image stays put.

use std::collections::VecDeque;

use ct_model::audio::{self, db_to_gain};

/// Lowest level the detectors resolve, in dB (avoids `log(0)`).
const FLOOR_DB: f32 = -200.0;

/// How far the limiter looks ahead. Gain reductions ramp in over this time, so peaks
/// are caught without clicks; it is also the limiter's latency.
pub const LIMITER_LOOKAHEAD_MS: f32 = 5.0;

/// One-pole smoothing coefficient for a time constant: after `ms` milliseconds a
/// step has been followed to 1 − 1/e (63 %).
///
/// Smoothing states are kept in `f64`: in `f32` a slow filter stalls short of its
/// target once each step is smaller than the value's precision.
pub fn time_coefficient(ms: f32, rate: u32) -> f64 {
    let samples = ms as f64 * 0.001 * rate as f64;
    if samples <= 0.0 {
        0.0
    } else {
        (-1.0 / samples).exp()
    }
}

/// Replaces the non-finite samples of a frame with silence. Smoothed detector and
/// gain states would otherwise turn NaN (`inf - inf`) and stay so.
fn silence_non_finite(frame: &mut [f32; 2]) {
    for sample in frame {
        if !sample.is_finite() {
            *sample = 0.0;
        }
    }
}

fn level_db(level: f32) -> f32 {
    if level > 0.0 {
        (20.0 * level.log10()).max(FLOOR_DB)
    } else {
        FLOOR_DB
    }
}

/// Static curve of the compressor: output level for an input level, in dB. Above
/// the threshold the level rises `ratio` times slower; within the knee the two lines
/// are joined by a parabola (soft knee).
pub fn compressor_curve(input_db: f32, threshold_db: f32, ratio: f32, knee_db: f32) -> f32 {
    let ratio = ratio.max(1.0);
    let over = input_db - threshold_db;
    if knee_db > 0.0 && 2.0 * over.abs() <= knee_db {
        let x = over + knee_db / 2.0;
        input_db + (1.0 / ratio - 1.0) * x * x / (2.0 * knee_db)
    } else if over > 0.0 {
        threshold_db + over / ratio
    } else {
        input_db
    }
}

/// Feed-forward compressor with peak detection and smoothed gain reduction.
#[derive(Debug, Clone)]
pub struct Compressor {
    threshold_db: f32,
    ratio: f32,
    knee_db: f32,
    attack: f64,
    release: f64,
    makeup_db: f32,
    /// Current gain change in dB (zero or negative).
    reduction_db: f64,
}

impl Compressor {
    pub fn new(settings: &audio::Compressor, rate: u32) -> Self {
        let mut compressor = Self {
            threshold_db: 0.0,
            ratio: 1.0,
            knee_db: 0.0,
            attack: 0.0,
            release: 0.0,
            makeup_db: 0.0,
            reduction_db: 0.0,
        };
        compressor.set(settings, rate);
        compressor
    }

    /// Changes the settings; the current gain reduction carries on from where it is.
    pub fn set(&mut self, settings: &audio::Compressor, rate: u32) {
        self.threshold_db = settings.threshold_db;
        self.ratio = settings.ratio.max(1.0);
        self.knee_db = settings.knee_db.max(0.0);
        self.attack = time_coefficient(settings.attack_ms, rate);
        self.release = time_coefficient(settings.release_ms, rate);
        self.makeup_db = settings.makeup_db;
    }

    /// Current gain reduction in dB (zero or negative, without makeup gain).
    pub fn reduction_db(&self) -> f32 {
        self.reduction_db as f32
    }

    /// Processes interleaved stereo in place. Non-finite samples (a corrupt float
    /// source) come out silent instead of leaving the gain reduction NaN for good.
    pub fn process(&mut self, frames: &mut [f32]) {
        for frame in frames.as_chunks_mut::<2>().0 {
            silence_non_finite(frame);
            let input = level_db(frame[0].abs().max(frame[1].abs()));
            let target = (compressor_curve(input, self.threshold_db, self.ratio, self.knee_db)
                - input) as f64;
            // Attack while the reduction deepens, release while it recovers.
            let coefficient = if target < self.reduction_db {
                self.attack
            } else {
                self.release
            };
            self.reduction_db = target + (self.reduction_db - target) * coefficient;
            let gain = db_to_gain(self.reduction_db as f32 + self.makeup_db);
            frame[0] *= gain;
            frame[1] *= gain;
        }
    }
}

/// Minimum of the last `len` values pushed (monotonic queue, O(1) amortized).
#[derive(Debug, Clone)]
struct SlidingMin {
    len: u64,
    count: u64,
    /// (index, value) with increasing values from front to back.
    queue: VecDeque<(u64, f32)>,
}

impl SlidingMin {
    fn new(len: usize) -> Self {
        Self {
            len: len.max(1) as u64,
            count: 0,
            queue: VecDeque::with_capacity(len + 1),
        }
    }

    fn push(&mut self, value: f32) -> f32 {
        while self.queue.back().is_some_and(|&(_, v)| v >= value) {
            self.queue.pop_back();
        }
        self.queue.push_back((self.count, value));
        self.count += 1;
        // The window holds the indices `count - len .. count`.
        while self
            .queue
            .front()
            .is_some_and(|&(i, _)| i + self.len < self.count)
        {
            self.queue.pop_front();
        }
        self.queue.front().map_or(value, |&(_, v)| v)
    }
}

/// Look-ahead peak limiter: keeps every output sample at or below the ceiling.
///
/// For each sample the gain that would bring it to the ceiling is held for the
/// look-ahead time, recovered with the release time, and averaged over the look-ahead
/// window. The average reaches the needed gain exactly when the delayed sample comes
/// out, so the reduction ramps in smoothly instead of clipping the peak.
#[derive(Debug, Clone)]
pub struct Limiter {
    ceiling: f32,
    release: f64,
    lookahead: usize,
    hold: SlidingMin,
    released: f64,
    /// Last `lookahead` released gains and their sum.
    window: VecDeque<f32>,
    window_sum: f64,
    /// Input delayed by `lookahead - 1` frames.
    delay: VecDeque<[f32; 2]>,
}

impl Limiter {
    pub fn new(settings: &audio::Limiter, rate: u32) -> Self {
        let lookahead = ((LIMITER_LOOKAHEAD_MS * 0.001 * rate as f32).round() as usize).max(1);
        Self {
            ceiling: db_to_gain(settings.ceiling_db.min(0.0)),
            release: time_coefficient(settings.release_ms, rate),
            lookahead,
            hold: SlidingMin::new(lookahead),
            released: 1.0,
            window: std::iter::repeat_n(1.0, lookahead).collect(),
            window_sum: lookahead as f64,
            delay: std::iter::repeat_n([0.0; 2], lookahead - 1).collect(),
        }
    }

    /// Changes ceiling and release (the look-ahead, and so the latency, stays).
    pub fn set(&mut self, settings: &audio::Limiter, rate: u32) {
        self.ceiling = db_to_gain(settings.ceiling_db.min(0.0));
        self.release = time_coefficient(settings.release_ms, rate);
    }

    /// Delay of the output in frames.
    pub fn latency(&self) -> usize {
        self.lookahead - 1
    }

    /// Processes interleaved stereo in place (the output is delayed by
    /// [`Self::latency`] frames). Non-finite samples come out silent: no gain keeps
    /// them below the ceiling.
    pub fn process(&mut self, frames: &mut [f32]) {
        for frame in frames.as_chunks_mut::<2>().0 {
            silence_non_finite(frame);
            let peak = frame[0].abs().max(frame[1].abs());
            let needed = if peak > self.ceiling {
                self.ceiling / peak
            } else {
                1.0
            };
            let held = self.hold.push(needed) as f64;
            self.released = if held < self.released {
                held
            } else {
                held + (self.released - held) * self.release
            };
            self.window.push_back(self.released as f32);
            self.window_sum += self.released as f32 as f64;
            if let Some(old) = self.window.pop_front() {
                self.window_sum -= old as f64;
            }
            let gain = (self.window_sum / self.lookahead as f64) as f32;
            self.delay.push_back([frame[0], frame[1]]);
            let [l, r] = self.delay.pop_front().unwrap_or([0.0; 2]);
            // The averaging guarantees the ceiling; the clamp only absorbs rounding.
            frame[0] = (l * gain).clamp(-self.ceiling, self.ceiling);
            frame[1] = (r * gain).clamp(-self.ceiling, self.ceiling);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn stereo(samples: impl IntoIterator<Item = f32>) -> Vec<f32> {
        samples.into_iter().flat_map(|s| [s, s]).collect()
    }

    fn sine(amplitude: f32, frames: usize) -> impl Iterator<Item = f32> {
        (0..frames).map(move |i| {
            amplitude * (i as f32 * 1000.0 * std::f32::consts::TAU / RATE as f32).sin()
        })
    }

    #[test]
    fn time_coefficient_reference_values() {
        // 10 ms at 48 kHz = 480 samples: exp(-1/480).
        assert!((time_coefficient(10.0, RATE) - 0.997_918_835).abs() < 1e-8);
        assert_eq!(time_coefficient(0.0, RATE), 0.0);
        // After the time constant a step is followed to 63 %.
        let c = time_coefficient(10.0, RATE);
        let mut y = 0.0;
        for _ in 0..480 {
            y = 1.0 + (y - 1.0) * c;
        }
        assert!((y - (1.0 - (-1.0f64).exp())).abs() < 1e-9);
    }

    #[test]
    fn compressor_static_curve() {
        // Hard knee, 4:1 above -20 dB.
        assert_eq!(compressor_curve(-30.0, -20.0, 4.0, 0.0), -30.0);
        assert_eq!(compressor_curve(-20.0, -20.0, 4.0, 0.0), -20.0);
        assert_eq!(compressor_curve(-8.0, -20.0, 4.0, 0.0), -17.0);
        assert_eq!(compressor_curve(0.0, -20.0, 2.0, 0.0), -10.0);
        // Soft knee of 10 dB: unchanged below -25, the straight line above -15, and
        // at the threshold 1/8 of the knee width times (1/R - 1) below it.
        assert_eq!(compressor_curve(-26.0, -20.0, 4.0, 10.0), -26.0);
        assert!((compressor_curve(-10.0, -20.0, 4.0, 10.0) - -17.5).abs() < 1e-5);
        let at_threshold = compressor_curve(-20.0, -20.0, 4.0, 10.0);
        assert!((at_threshold - (-20.0 - 0.75 * 25.0 / 20.0)).abs() < 1e-5);
        // Continuous at the knee edges.
        for edge in [-25.0, -15.0] {
            let below = compressor_curve(edge - 1e-3, -20.0, 4.0, 10.0);
            let above = compressor_curve(edge + 1e-3, -20.0, 4.0, 10.0);
            assert!((below - above).abs() < 1e-2, "edge {edge}");
        }
        // Ratio 1 changes nothing.
        assert_eq!(compressor_curve(-3.0, -20.0, 1.0, 6.0), -3.0);
    }

    #[test]
    fn compressor_settles_on_the_static_curve() {
        let settings = audio::Compressor {
            threshold_db: -20.0,
            ratio: 4.0,
            knee_db: 0.0,
            attack_ms: 5.0,
            release_ms: 50.0,
            makeup_db: 0.0,
        };
        let mut c = Compressor::new(&settings, RATE);
        // A constant level of -8 dBFS is reduced by 9 dB.
        let level = db_to_gain(-8.0);
        let mut block = stereo(std::iter::repeat_n(level, RATE as usize / 2));
        c.process(&mut block);
        assert!((c.reduction_db() + 9.0).abs() < 1e-3);
        let out = block[block.len() - 1];
        assert!((out - db_to_gain(-17.0)).abs() < 1e-4);
    }

    #[test]
    fn compressor_attack_and_release_times() {
        let settings = audio::Compressor {
            threshold_db: -20.0,
            ratio: 4.0,
            knee_db: 0.0,
            attack_ms: 10.0,
            release_ms: 100.0,
            makeup_db: 0.0,
        };
        let mut c = Compressor::new(&settings, RATE);
        // Step from quiet to -8 dBFS: after the attack time 63 % of the 9 dB reduction.
        let mut loud = stereo(std::iter::repeat_n(db_to_gain(-8.0), 480));
        c.process(&mut loud);
        let expected = -9.0 * (1.0 - (-1.0f32).exp());
        assert!(
            (c.reduction_db() - expected).abs() < 0.05,
            "{} after the attack time",
            c.reduction_db()
        );
        let mut loud = stereo(std::iter::repeat_n(db_to_gain(-8.0), RATE as usize));
        c.process(&mut loud);
        // Back below the threshold: after the release time 37 % of the reduction left.
        let mut quiet = stereo(std::iter::repeat_n(db_to_gain(-40.0), 4800));
        c.process(&mut quiet);
        let expected = -9.0 * (-1.0f32).exp();
        assert!(
            (c.reduction_db() - expected).abs() < 0.05,
            "{} after the release time",
            c.reduction_db()
        );
    }

    #[test]
    fn compressor_makeup_gain() {
        let settings = audio::Compressor {
            threshold_db: -20.0,
            makeup_db: 6.0,
            ..Default::default()
        };
        let mut c = Compressor::new(&settings, RATE);
        let mut quiet = stereo(std::iter::repeat_n(0.01, 100));
        c.process(&mut quiet);
        assert!((quiet[198] - 0.01 * db_to_gain(6.0)).abs() < 1e-6);
    }

    #[test]
    fn sliding_minimum() {
        let mut m = SlidingMin::new(3);
        let out: Vec<f32> = [5.0, 3.0, 4.0, 6.0, 7.0, 8.0, 1.0, 9.0]
            .into_iter()
            .map(|v| m.push(v))
            .collect();
        assert_eq!(out, [5.0, 3.0, 3.0, 3.0, 4.0, 6.0, 1.0, 1.0]);
    }

    #[test]
    fn limiter_holds_the_ceiling_without_steps() {
        let settings = audio::Limiter {
            ceiling_db: -3.0,
            release_ms: 50.0,
        };
        let mut limiter = Limiter::new(&settings, RATE);
        let ceiling = db_to_gain(-3.0);
        // Quiet sine with loud bursts of up to +6 dBFS and single-sample spikes.
        let mut input: Vec<f32> = sine(0.3, RATE as usize)
            .enumerate()
            .map(|(i, s)| match i {
                12_000..18_000 => s * 6.0,
                30_000 => 1.9,
                30_001 => -1.7,
                _ => s,
            })
            .collect();
        input.extend(std::iter::repeat_n(0.0, 512));
        let mut out = stereo(input.iter().copied());
        limiter.process(&mut out);
        let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak <= ceiling + 1e-6, "peak {peak} over ceiling {ceiling}");
        assert!(peak > ceiling * 0.98, "loud parts reach the ceiling");

        // The output is the input delayed by the latency, unchanged while quiet.
        let latency = limiter.latency();
        assert_eq!(latency, 239);
        for i in 1_000..10_000 {
            assert!(
                (out[(i + latency) * 2] - input[i]).abs() < 1e-6,
                "sample {i}"
            );
        }
        // Gain changes are smooth: no sample-to-sample gain step of a click.
        let gains: Vec<f32> = (2_000..40_000)
            .filter(|&i| input[i].abs() > 0.05)
            .map(|i| out[(i + latency) * 2] / input[i])
            .collect();
        let max_step = gains
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0f32, f32::max);
        assert!(max_step < 0.02, "gain step {max_step}");
        // Recovered after the release (11 000 samples are 4.6 release times).
        let i = 29_000;
        assert!((out[(i + latency) * 2] - input[i]).abs() < 5e-3);
    }

    #[test]
    fn non_finite_samples_leave_compressor_and_limiter_working() {
        let settings = audio::Compressor::default();
        let mut compressor = Compressor::new(&settings, RATE);
        let ceiling = audio::Limiter::default();
        let mut limiter = Limiter::new(&ceiling, RATE);
        let mut reference = Compressor::new(&settings, RATE);
        let mut reference_limiter = Limiter::new(&ceiling, RATE);
        let tone: Vec<f32> = sine(0.5, 4_800).collect();
        for bad in [f32::INFINITY, f32::NAN, f32::NEG_INFINITY] {
            let mut input = stereo(tone.iter().copied());
            input[2_000] = bad;
            input[2_001] = bad;
            let mut out = input.clone();
            compressor.process(&mut out);
            limiter.process(&mut out);
            assert!(out.iter().all(|s| s.is_finite()), "{bad}");
            assert!(compressor.reduction_db().is_finite(), "{bad}");
            // The same as silence there: the processors carry on unharmed.
            let mut silent = input.clone();
            silent[2_000] = 0.0;
            silent[2_001] = 0.0;
            reference.process(&mut silent);
            reference_limiter.process(&mut silent);
            assert_eq!(out, silent, "{bad}");
        }
    }
}
