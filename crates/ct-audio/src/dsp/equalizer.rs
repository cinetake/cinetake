//! Voice cleanup equalizer: a rumble high-pass and three tone bands, built from
//! biquad sections (the RBJ audio EQ cookbook) on interleaved stereo.
//!
//! - The high-pass is a 4th-order Butterworth (two sections, 24 dB per octave, −3 dB
//!   at the cutoff): steep enough to remove handling noise, wind and traffic rumble
//!   below a voice without thinning the voice itself.
//! - The low shelf (at [`audio::Equalizer::LOW_SHELF_HZ`]) and the high shelf (at
//!   [`audio::Equalizer::HIGH_SHELF_HZ`]) have a slope of 1 (Butterworth-like, no
//!   overshoot); the mid band is a peak with a Q of 1 (about 1.4 octaves wide), so its
//!   gain is reached exactly at its center frequency.
//!
//! Coefficients follow the sample rate (corner frequencies above 45 % of it are moved
//! down to it). Each channel keeps its filter state in `f64` across calls (direct
//! form I), so a stream cut into chunks sounds exactly like one processed at once,
//! and a change of the settings carries on without starting over. Sections at 0 dB,
//! and the high-pass when off, pass the sound bit-exact.

use ct_model::audio;

/// Q of the two sections of a 4th-order Butterworth high-pass: 1 / (2 cos(π/8)) and
/// 1 / (2 cos(3π/8)).
const BUTTERWORTH_Q: [f64; 2] = [0.541_196_100_146_197, 1.306_562_964_876_377];
/// Q of the mid peak.
const MID_Q: f64 = 1.0;
/// Highest corner frequency, as a fraction of the sample rate (below Nyquist).
const MAX_CORNER: f64 = 0.45;
/// Filter states below this are flushed to zero (avoids denormal arithmetic in the
/// tails of silence; far below any audible level).
const FLUSH: f64 = 1e-30;

/// Normalized biquad coefficients (`a0` = 1).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Coefficients {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
}

impl Coefficients {
    fn normalized(b: [f64; 3], a: [f64; 3]) -> Self {
        Self {
            b0: b[0] / a[0],
            b1: b[1] / a[0],
            b2: b[2] / a[0],
            a1: a[1] / a[0],
            a2: a[2] / a[0],
        }
    }

    /// Angular frequency of `hz` at `rate`, kept below Nyquist.
    fn omega(hz: f32, rate: u32) -> f64 {
        let rate = rate.max(1) as f64;
        let hz = (hz as f64).clamp(1.0, MAX_CORNER * rate);
        std::f64::consts::TAU * hz / rate
    }

    fn high_pass(hz: f32, q: f64, rate: u32) -> Self {
        let w = Self::omega(hz, rate);
        let (sin, cos) = w.sin_cos();
        let alpha = sin / (2.0 * q);
        Self::normalized(
            [(1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0],
            [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
        )
    }

    fn peak(hz: f32, gain_db: f32, q: f64, rate: u32) -> Self {
        let w = Self::omega(hz, rate);
        let (sin, cos) = w.sin_cos();
        let a = 10f64.powf(gain_db as f64 / 40.0);
        let alpha = sin / (2.0 * q);
        Self::normalized(
            [1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a],
            [1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a],
        )
    }

    /// A shelf with a slope of 1; `high` selects the high shelf.
    fn shelf(hz: f32, gain_db: f32, high: bool, rate: u32) -> Self {
        let w = Self::omega(hz, rate);
        let (sin, cos) = w.sin_cos();
        let a = 10f64.powf(gain_db as f64 / 40.0);
        // alpha = sin/2 · sqrt((A + 1/A)(1/S − 1) + 2) with S = 1.
        let two_root_a_alpha = 2.0 * a.sqrt() * sin / std::f64::consts::SQRT_2;
        let (plus, minus) = (a + 1.0, a - 1.0);
        if high {
            Self::normalized(
                [
                    a * (plus + minus * cos + two_root_a_alpha),
                    -2.0 * a * (minus + plus * cos),
                    a * (plus + minus * cos - two_root_a_alpha),
                ],
                [
                    plus - minus * cos + two_root_a_alpha,
                    2.0 * (minus - plus * cos),
                    plus - minus * cos - two_root_a_alpha,
                ],
            )
        } else {
            Self::normalized(
                [
                    a * (plus - minus * cos + two_root_a_alpha),
                    2.0 * a * (minus - plus * cos),
                    a * (plus - minus * cos - two_root_a_alpha),
                ],
                [
                    plus + minus * cos + two_root_a_alpha,
                    -2.0 * (minus + plus * cos),
                    plus + minus * cos - two_root_a_alpha,
                ],
            )
        }
    }
}

/// Past inputs and outputs of one channel of a section.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct History {
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
}

/// One biquad section on two channels.
#[derive(Debug, Clone)]
struct Section {
    coefficients: Coefficients,
    history: [History; 2],
    /// Whether it changes the sound (otherwise it is skipped and keeps no state).
    active: bool,
}

impl Section {
    fn new() -> Self {
        Self {
            coefficients: Coefficients::normalized([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
            history: [History::default(); 2],
            active: false,
        }
    }

    /// Takes over new coefficients. A section that starts working again starts from
    /// silence; one that keeps working carries on from its state.
    fn set(&mut self, coefficients: Coefficients, active: bool) {
        if active && !self.active {
            self.history = [History::default(); 2];
        }
        self.coefficients = coefficients;
        self.active = active;
    }

    fn run(&mut self, channel: usize, x: f64) -> f64 {
        let c = &self.coefficients;
        let h = &mut self.history[channel];
        let y = c.b0 * x + c.b1 * h.x1 + c.b2 * h.x2 - c.a1 * h.y1 - c.a2 * h.y2;
        h.x2 = h.x1;
        h.x1 = x;
        h.y2 = h.y1;
        h.y1 = if y.abs() < FLUSH { 0.0 } else { y };
        h.y1
    }
}

/// The equalizer of one clip at one sample rate.
#[derive(Debug, Clone)]
pub struct Equalizer {
    rate: u32,
    settings: Option<audio::Equalizer>,
    /// The two high-pass sections, the low shelf, the mid peak and the high shelf.
    sections: [Section; 5],
}

impl Equalizer {
    pub fn new(settings: &audio::Equalizer, rate: u32) -> Self {
        let mut equalizer = Self {
            rate,
            settings: None,
            sections: std::array::from_fn(|_| Section::new()),
        };
        equalizer.set(settings);
        equalizer
    }

    /// Changes the settings (kept within their ranges); the filters carry on from
    /// their state, so a slider dragged during playback does not interrupt the sound.
    pub fn set(&mut self, settings: &audio::Equalizer) {
        let eq = settings.sanitized();
        if self.settings == Some(eq) {
            return;
        }
        self.settings = Some(eq);
        let rate = self.rate;
        for (section, q) in self.sections[..2].iter_mut().zip(BUTTERWORTH_Q) {
            section.set(
                Coefficients::high_pass(eq.high_pass_hz, q, rate),
                eq.high_pass,
            );
        }
        self.sections[2].set(
            Coefficients::shelf(audio::Equalizer::LOW_SHELF_HZ, eq.low_db, false, rate),
            eq.low_db != 0.0,
        );
        self.sections[3].set(
            Coefficients::peak(eq.mid_hz, eq.mid_db, MID_Q, rate),
            eq.mid_db != 0.0,
        );
        self.sections[4].set(
            Coefficients::shelf(audio::Equalizer::HIGH_SHELF_HZ, eq.high_db, true, rate),
            eq.high_db != 0.0,
        );
    }

    /// Forgets the past input (after a jump): the next sample is filtered as if
    /// silence came before it.
    pub fn reset(&mut self) {
        for section in &mut self.sections {
            section.history = [History::default(); 2];
        }
    }

    /// Processes interleaved stereo in place. Non-finite samples (a corrupt float
    /// source) are filtered as silence instead of leaving the filter states NaN.
    pub fn process(&mut self, frames: &mut [f32]) {
        if self.sections.iter().all(|s| !s.active) {
            return;
        }
        for frame in frames.as_chunks_mut::<2>().0 {
            for (channel, sample) in frame.iter_mut().enumerate() {
                let mut y = if sample.is_finite() {
                    *sample as f64
                } else {
                    0.0
                };
                for section in self.sections.iter_mut().filter(|s| s.active) {
                    y = section.run(channel, y);
                }
                if !y.is_finite() {
                    // Unreachable with finite input and stable filters; never stays.
                    self.reset();
                    y = 0.0;
                }
                *sample = y.clamp(-f32::MAX as f64, f32::MAX as f64) as f32;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::EffectChain;
    use ct_model::audio::AudioEffects;

    const RATE: u32 = 48_000;

    /// One second of a stereo sine of `hz` at `rate` (amplitude 0.5).
    fn sine(hz: f64, rate: u32) -> Vec<f32> {
        (0..rate)
            .flat_map(|i| {
                let s = (0.5 * (std::f64::consts::TAU * hz * i as f64 / rate as f64).sin()) as f32;
                [s, s]
            })
            .collect()
    }

    fn rms(samples: &[f32]) -> f64 {
        (samples.iter().map(|s| (*s as f64).powi(2)).sum::<f64>() / samples.len() as f64).sqrt()
    }

    /// Gain in dB the equalizer gives a sine of `hz`, measured over the second half
    /// second (after the filters settled).
    fn gain_db(settings: &audio::Equalizer, hz: f64, rate: u32) -> f64 {
        let input = sine(hz, rate);
        let mut output = input.clone();
        Equalizer::new(settings, rate).process(&mut output);
        let half = input.len() / 2;
        20.0 * (rms(&output[half..]) / rms(&input[half..])).log10()
    }

    fn flat() -> audio::Equalizer {
        audio::Equalizer {
            high_pass: false,
            ..Default::default()
        }
    }

    /// A test signal with low and high content and a step.
    fn voice_like(frames: usize) -> Vec<f32> {
        (0..frames)
            .flat_map(|i| {
                let t = i as f64 / RATE as f64;
                let l = 0.3 * (std::f64::consts::TAU * 35.0 * t).sin()
                    + 0.2 * (std::f64::consts::TAU * 1_200.0 * t).sin()
                    + if i > frames / 2 { 0.1 } else { 0.0 };
                let r = 0.25 * (std::f64::consts::TAU * 3_100.0 * t).cos();
                [l as f32, r as f32]
            })
            .collect()
    }

    fn busy() -> audio::Equalizer {
        audio::Equalizer {
            high_pass: true,
            high_pass_hz: 80.0,
            low_db: 4.0,
            mid_db: 6.0,
            mid_hz: 2_500.0,
            high_db: -5.0,
        }
    }

    #[test]
    fn the_high_pass_removes_rumble_and_keeps_the_voice() {
        let settings = audio::Equalizer::default();
        assert_eq!(settings.high_pass_hz, 80.0);
        let rumble = gain_db(&settings, 30.0, RATE);
        assert!(rumble < -30.0, "30 Hz: {rumble:.1} dB");
        let voice = gain_db(&settings, 1_000.0, RATE);
        assert!(voice.abs() < 0.05, "1 kHz: {voice:.3} dB");
        // Butterworth: −3 dB at the cutoff.
        let cutoff = gain_db(&settings, 80.0, RATE);
        assert!((cutoff + 3.0).abs() < 0.2, "80 Hz: {cutoff:.2} dB");
        // Off, it passes the rumble unchanged.
        assert_eq!(gain_db(&flat(), 30.0, RATE), 0.0);
    }

    #[test]
    fn bands_reach_their_gain() {
        // The mid peak reaches its gain exactly at its center.
        for (hz, rate) in [(2_500.0, RATE), (1_000.0, 44_100), (4_000.0, 96_000)] {
            let settings = audio::Equalizer {
                mid_db: 6.0,
                mid_hz: hz as f32,
                ..flat()
            };
            let at_center = gain_db(&settings, hz, rate);
            assert!(
                (at_center - 6.0).abs() < 0.05,
                "{hz} Hz at {rate}: {at_center:.3} dB"
            );
            // An octave and a half away, little is left.
            let away = gain_db(&settings, hz / 2.8, rate);
            assert!(away < 2.0, "{away}");
        }
        let cut = audio::Equalizer {
            mid_db: -6.0,
            ..flat()
        };
        assert!((gain_db(&cut, 2_500.0, RATE) + 6.0).abs() < 0.05);
        // The shelves reach their gain well inside the shelf, half of it at the corner.
        let low = audio::Equalizer {
            low_db: 6.0,
            ..flat()
        };
        let deep = gain_db(&low, 40.0, RATE);
        assert!((deep - 6.0).abs() < 0.3, "40 Hz: {deep:.2} dB");
        let corner = gain_db(&low, 200.0, RATE);
        assert!((corner - 3.0).abs() < 0.2, "200 Hz: {corner:.2} dB");
        assert!(gain_db(&low, 3_000.0, RATE).abs() < 0.1);
        let high = audio::Equalizer {
            high_db: 6.0,
            ..flat()
        };
        let bright = gain_db(&high, 18_000.0, RATE);
        assert!((bright - 6.0).abs() < 0.5, "18 kHz: {bright:.2} dB");
        assert!(gain_db(&high, 500.0, RATE).abs() < 0.1);
    }

    #[test]
    fn corners_above_nyquist_stay_stable() {
        // At 16 kHz the high shelf's corner lies at Nyquist: it moves below it.
        let high = audio::Equalizer {
            high_db: 12.0,
            ..flat()
        };
        let mut out = sine(3_000.0, 16_000);
        Equalizer::new(&high, 16_000).process(&mut out);
        assert!(out.iter().all(|s| s.is_finite() && s.abs() < 4.0));
    }

    #[test]
    fn a_stream_cut_into_blocks_sounds_like_one_processed_at_once() {
        let input = voice_like(9_000);
        let mut whole = input.clone();
        Equalizer::new(&busy(), RATE).process(&mut whole);
        for sizes in [[1, 7, 480], [480, 480, 480], [1_000, 3, 64]] {
            let mut eq = Equalizer::new(&busy(), RATE);
            let mut split = input.clone();
            let mut rest = split.as_mut_slice();
            let mut i = 0;
            while !rest.is_empty() {
                let n = (sizes[i % sizes.len()] * 2).min(rest.len());
                let (chunk, tail) = rest.split_at_mut(n);
                eq.process(chunk);
                rest = tail;
                i += 1;
            }
            assert_eq!(split, whole, "{sizes:?}");
        }
        assert_ne!(whole, input);
    }

    #[test]
    fn a_reset_starts_over_like_a_new_filter() {
        let input = voice_like(4_800);
        let mut fresh = input.clone();
        Equalizer::new(&busy(), RATE).process(&mut fresh);
        let mut eq = Equalizer::new(&busy(), RATE);
        let mut before = voice_like(3_000);
        before.reverse();
        eq.process(&mut before);
        // Without the reset the past input is still heard.
        let mut carried = input.clone();
        eq.clone().process(&mut carried);
        assert_ne!(carried, fresh);
        eq.reset();
        let mut after = input.clone();
        eq.process(&mut after);
        assert_eq!(after, fresh);
    }

    #[test]
    fn non_finite_input_gives_finite_output_and_the_filter_carries_on() {
        let tone = voice_like(4_800);
        let mut reference = Equalizer::new(&busy(), RATE);
        let mut eq = Equalizer::new(&busy(), RATE);
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut input = tone.clone();
            input[2_000] = bad;
            input[2_001] = bad;
            input[3_333] = bad;
            let mut out = input.clone();
            eq.process(&mut out);
            assert!(out.iter().all(|s| s.is_finite()), "{bad}");
            // Exactly as if silence had been there.
            let mut silent = input.clone();
            for i in [2_000, 2_001, 3_333] {
                silent[i] = 0.0;
            }
            reference.process(&mut silent);
            assert_eq!(out, silent, "{bad}");
        }
        // Huge finite input stays finite too.
        let mut huge = vec![f32::MAX, -f32::MAX, f32::MAX, f32::MAX];
        let mut boost = Equalizer::new(
            &audio::Equalizer {
                low_db: 12.0,
                mid_db: 12.0,
                high_db: 12.0,
                ..Default::default()
            },
            RATE,
        );
        boost.process(&mut huge);
        assert!(huge.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn inactive_sections_pass_the_sound_unchanged_and_settings_change_in_place() {
        let input = voice_like(2_000);
        let mut out = input.clone();
        let mut eq = Equalizer::new(&flat(), RATE);
        eq.process(&mut out);
        assert_eq!(out, input, "flat is bit-exact");
        // Changing a gain while playing keeps the other sections' states: the same as
        // a filter that had the new setting since the change.
        let mut a = Equalizer::new(&busy(), RATE);
        let mut first = input[..1_000].to_vec();
        a.process(&mut first);
        let mut b = a.clone();
        a.set(&audio::Equalizer {
            mid_db: 3.0,
            ..busy()
        });
        b.sections[3].coefficients = Coefficients::peak(2_500.0, 3.0, MID_Q, RATE);
        let (mut x, mut y) = (input[1_000..].to_vec(), input[1_000..].to_vec());
        a.process(&mut x);
        b.process(&mut y);
        assert_eq!(x, y);
    }

    #[test]
    fn the_chain_runs_the_equalizer_before_the_static_gain() {
        let mut effects = AudioEffects {
            equalizer: Some(audio::Equalizer::default()),
            ..Default::default()
        };
        assert!(EffectChain::is_needed(&effects));
        assert!(!EffectChain::needs_analysis(&effects));
        assert_eq!(EffectChain::processing_rate(&effects, 44_100), 44_100);
        let mut chain = EffectChain::new(&effects, RATE, None);
        assert_eq!(chain.latency(), 0);
        let mut block = vec![0.0f32; EffectChain::BLOCK * 2];
        let rumble = sine(30.0, RATE);
        let mut processed = Vec::new();
        for part in rumble.chunks(EffectChain::BLOCK * 2) {
            block[..part.len()].copy_from_slice(part);
            chain.process_block(&mut block);
            processed.extend_from_slice(&block[..part.len()]);
        }
        let half = processed.len() / 2;
        assert!(rms(&processed[half..]) < rms(&rumble[half..]) * 0.05);
        // Settings change in place; adding or removing it needs a new chain.
        effects.equalizer = Some(audio::Equalizer {
            high_pass_hz: 120.0,
            ..Default::default()
        });
        assert!(chain.update(&effects));
        effects.equalizer = None;
        assert!(!chain.update(&effects));
        effects.equalizer = Some(audio::Equalizer::default());
        let mut plain = EffectChain::new(&AudioEffects::default(), RATE, None);
        assert!(!plain.update(&effects));
    }
}
