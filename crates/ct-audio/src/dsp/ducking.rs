//! Ducking: lowers a track (usually music) while speech plays on other tracks.

use ct_model::audio::{Ducking, db_to_gain};

use super::dynamics::time_coefficient;

/// Averaging time of the speech level.
const DETECTOR_MS: f32 = 10.0;
/// The track stays lowered this long after the speech level drops below the
/// threshold, so short pauses between words do not let the music swell.
pub const DUCKING_HOLD_MS: f32 = 250.0;
/// Lowest level the detector resolves, in dB.
const FLOOR_DB: f32 = -200.0;

/// Level of the speech (key) signal: mean power over about 10 ms, in dBFS.
#[derive(Debug, Clone)]
pub struct KeyDetector {
    coefficient: f64,
    power: f64,
}

impl KeyDetector {
    pub fn new(rate: u32) -> Self {
        Self {
            coefficient: time_coefficient(DETECTOR_MS, rate),
            power: 0.0,
        }
    }

    /// Feeds one stereo frame; returns the current level in dBFS. A non-finite sample
    /// (a corrupt float source) counts as silence, and one too loud to square in `f32`
    /// counts at its `f64` power: the average must never turn NaN, which would stop
    /// the ducking for good.
    pub fn next(&mut self, left: f32, right: f32) -> f32 {
        let mut power = ((left * left + right * right) * 0.5) as f64;
        if !power.is_finite() {
            let square = |sample: f32| {
                if sample.is_finite() {
                    f64::from(sample).powi(2)
                } else {
                    0.0
                }
            };
            power = (square(left) + square(right)) * 0.5;
        }
        self.power = power + (self.power - power) * self.coefficient;
        if self.power > 0.0 {
            ((10.0 * self.power.log10()) as f32).max(FLOOR_DB)
        } else {
            FLOOR_DB
        }
    }
}

/// Gain of one ducked track, following the key level with attack and release.
#[derive(Debug, Clone)]
pub struct Ducker {
    depth_db: f32,
    threshold_db: f32,
    attack: f64,
    release: f64,
    hold: u32,
    /// Frames left until the hold ends.
    holding: u32,
    gain_db: f64,
}

impl Ducker {
    pub fn new(settings: &Ducking, rate: u32) -> Self {
        let mut ducker = Self {
            depth_db: 0.0,
            threshold_db: 0.0,
            attack: 0.0,
            release: 0.0,
            hold: (DUCKING_HOLD_MS * 0.001 * rate as f32) as u32,
            holding: 0,
            gain_db: 0.0,
        };
        ducker.set(settings, rate);
        ducker
    }

    /// Changes the settings; the current gain glides on from where it is.
    pub fn set(&mut self, settings: &Ducking, rate: u32) {
        self.depth_db = settings.depth_db.max(0.0);
        self.threshold_db = settings.threshold_db;
        self.attack = time_coefficient(settings.attack_ms, rate);
        self.release = time_coefficient(settings.release_ms, rate);
    }

    /// Current gain change in dB (zero or negative).
    pub fn gain_db(&self) -> f32 {
        self.gain_db as f32
    }

    /// Advances by one frame with the key level `key_db`; returns the linear gain.
    pub fn next(&mut self, key_db: f32) -> f32 {
        if key_db > self.threshold_db {
            self.holding = self.hold;
        } else {
            self.holding = self.holding.saturating_sub(1);
        }
        let speech = key_db > self.threshold_db || self.holding > 0;
        let target = if speech { -self.depth_db as f64 } else { 0.0 };
        let coefficient = if target < self.gain_db {
            self.attack
        } else {
            self.release
        };
        self.gain_db = target + (self.gain_db - target) * coefficient;
        db_to_gain(self.gain_db as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detector_reads_the_power_level() {
        let mut d = KeyDetector::new(48_000);
        let mut level = FLOOR_DB;
        for i in 0..4_800 {
            // Full-scale sine: mean power 0.5 = -3 dB.
            let s = (i as f32 * 0.13).sin();
            level = d.next(s, s);
        }
        assert!((level - -3.01).abs() < 0.3, "{level}");
        assert_eq!(KeyDetector::new(48_000).next(0.0, 0.0), FLOOR_DB);
    }

    #[test]
    fn ducks_with_attack_hold_and_release() {
        let settings = Ducking {
            depth_db: 12.0,
            threshold_db: -40.0,
            attack_ms: 50.0,
            release_ms: 200.0,
        };
        let rate = 48_000;
        let mut ducker = Ducker::new(&settings, rate);
        // Quiet key: no change.
        for _ in 0..1_000 {
            assert_eq!(ducker.next(-60.0), 1.0);
        }
        // Speech: after the attack time 63 % of the depth.
        for _ in 0..2_400 {
            ducker.next(-20.0);
        }
        let expected = -12.0 * (1.0 - (-1.0f32).exp());
        assert!((ducker.gain_db() - expected).abs() < 0.05);
        for _ in 0..48_000 {
            ducker.next(-20.0);
        }
        assert!((ducker.gain_db() + 12.0).abs() < 1e-3);
        // A pause shorter than the hold keeps the track down.
        for _ in 0..(rate as usize / 5) {
            ducker.next(-80.0);
        }
        assert!((ducker.gain_db() + 12.0).abs() < 1e-3);
        // After the hold the release time brings back 63 %.
        let hold_left = (DUCKING_HOLD_MS * 0.001 * rate as f32) as usize - rate as usize / 5;
        for _ in 0..hold_left + 9_600 {
            ducker.next(-80.0);
        }
        let expected = -12.0 * (-1.0f32).exp();
        assert!(
            (ducker.gain_db() - expected).abs() < 0.05,
            "{}",
            ducker.gain_db()
        );
    }

    #[test]
    fn non_finite_and_huge_key_samples_keep_the_detector_working() {
        // Samples too loud to square in f32 are measured, not turned into NaN.
        let mut detector = KeyDetector::new(48_000);
        for (left, right) in [(1e30, -1e30), (f32::MAX, f32::NEG_INFINITY)] {
            let level = detector.next(left, right);
            assert!(
                level.is_finite() && level > 500.0,
                "{left} {right}: {level}"
            );
        }
        let mut detector = KeyDetector::new(48_000);
        for (left, right) in [
            (f32::INFINITY, 0.5),
            (f32::NAN, f32::NAN),
            (f32::NEG_INFINITY, f32::INFINITY),
        ] {
            assert!(detector.next(left, right).is_finite(), "{left} {right}");
        }
        // Speech afterwards still reads as speech, and silence as silence.
        let mut level = FLOOR_DB;
        for i in 0..48_000 {
            let s = (i as f32 * 0.13).sin();
            level = detector.next(s, s);
        }
        assert!((level - -3.01).abs() < 0.3, "{level}");
        for _ in 0..48_000 {
            level = detector.next(0.0, 0.0);
        }
        assert!(level < -100.0, "{level}");
    }
}
