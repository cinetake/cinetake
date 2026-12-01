//! Loudness (EBU R128 / ITU-R BS.1770) and peak measurement, and the gains of the
//! leveling and normalization effects derived from them.

use ct_model::audio::{AudioEffects, gain_to_db};
use ebur128::{EbuR128, Mode};

/// Largest boost leveling or normalization applies; quieter clips are mostly noise.
pub const MAX_BOOST_DB: f32 = 24.0;
/// Largest cut leveling or normalization applies.
pub const MAX_CUT_DB: f32 = 40.0;

/// Measured loudness of a piece of audio.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Loudness {
    /// Integrated loudness in LUFS; `None` when the audio is silent or shorter than
    /// one 400 ms measuring block.
    pub integrated_lufs: Option<f64>,
    /// Highest absolute sample value (linear, 1.0 = full scale).
    pub peak: f32,
}

#[cfg(test)]
#[path = "loudness_checked_tests.rs"]
mod checked_tests;

impl Loudness {
    /// Gain in dB that the clip's leveling and normalization apply (zero when neither
    /// is set or nothing could be measured). With both, the clip is leveled but its
    /// peak never exceeds the normalization target.
    pub fn gain_db(&self, effects: &AudioEffects) -> f32 {
        let leveling = effects.leveling.and_then(|l| {
            self.integrated_lufs
                .map(|lufs| (l.target_lufs as f64 - lufs) as f32)
        });
        let normalize = effects
            .normalize
            .filter(|_| self.peak > 0.0)
            .map(|n| n.peak_db - gain_to_db(self.peak));
        let gain = match (leveling, normalize) {
            (Some(l), Some(n)) => l.min(n),
            (Some(g), None) | (None, Some(g)) => g,
            (None, None) => 0.0,
        };
        gain.clamp(-MAX_CUT_DB, MAX_BOOST_DB)
    }
}

/// Accumulates audio and reports its [`Loudness`].
pub struct LoudnessMeter {
    meter: Option<EbuR128>,
    channels: usize,
    peak: f32,
}

impl LoudnessMeter {
    /// Opt-in error-bearing construction; ordinary playback keeps `new` below.
    pub fn new_checked(channels: u32, rate: u32) -> Result<Self, String> {
        let meter = EbuR128::new(channels, rate, Mode::I).map_err(|e| e.to_string())?;
        Ok(Self {
            meter: Some(meter),
            channels: channels as usize,
            peak: 0.0,
        })
    }

    /// Adds only complete, finite frames and preserves actual meter errors.
    pub fn add_checked(&mut self, samples: &[f32]) -> Result<(), String> {
        if !samples.len().is_multiple_of(self.channels) || samples.iter().any(|s| !s.is_finite()) {
            return Err("invalid loudness input frames".into());
        }
        let meter = self.meter.as_mut().ok_or("loudness meter is unavailable")?;
        meter.add_frames_f32(samples).map_err(|e| e.to_string())?;
        self.peak = samples.iter().fold(self.peak, |peak, s| peak.max(s.abs()));
        Ok(())
    }

    /// Pinned ebur128 returns negative infinity when no block passes its gate
    /// (including short or silent input). Other errors/nonfinite values refuse.
    pub fn loudness_checked(&self) -> Result<Loudness, String> {
        let value = self
            .meter
            .as_ref()
            .ok_or("loudness meter is unavailable")?
            .loudness_global()
            .map_err(|e| e.to_string())?;
        let integrated_lufs = if value.is_finite() {
            Some(value)
        } else if value == f64::NEG_INFINITY {
            None
        } else {
            return Err("invalid measured loudness".into());
        };
        Ok(Loudness {
            integrated_lufs,
            peak: self.peak,
        })
    }

    /// A meter for interleaved audio with `channels` channels at `rate` Hz.
    pub fn new(channels: u32, rate: u32) -> Self {
        let meter = EbuR128::new(channels, rate, Mode::I)
            .map_err(|e| log::warn!("loudness meter: {e}"))
            .ok();
        Self {
            meter,
            channels: channels.max(1) as usize,
            peak: 0.0,
        }
    }

    /// Adds interleaved samples.
    pub fn add(&mut self, samples: &[f32]) {
        let whole = samples.len() / self.channels * self.channels;
        let samples = &samples[..whole];
        self.peak = samples.iter().fold(self.peak, |m, s| m.max(s.abs()));
        if let Some(meter) = &mut self.meter
            && let Err(err) = meter.add_frames_f32(samples)
        {
            log::warn!("loudness meter: {err}");
            self.meter = None;
        }
    }

    pub fn loudness(&self) -> Loudness {
        let integrated_lufs = self
            .meter
            .as_ref()
            .and_then(|m| m.loudness_global().ok())
            .filter(|l| l.is_finite());
        Loudness {
            integrated_lufs,
            peak: self.peak,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_model::audio::{Leveling, Normalize};

    fn sine(amplitude: f32, frequency: f32, rate: u32, seconds: f32) -> Vec<f32> {
        (0..(rate as f32 * seconds) as usize)
            .flat_map(|i| {
                let s =
                    amplitude * (i as f32 * frequency * std::f32::consts::TAU / rate as f32).sin();
                [s, s]
            })
            .collect()
    }

    #[test]
    fn r128_of_a_known_sine() {
        // BS.1770: a 1 kHz sine at full scale in one channel reads -3.01 LUFS, so in
        // both channels at amplitude 0.1 (-20 dBFS) it reads -20 LUFS.
        let mut meter = LoudnessMeter::new(2, 48_000);
        meter.add(&sine(0.1, 1000.0, 48_000, 5.0));
        let l = meter.loudness();
        let lufs = l.integrated_lufs.unwrap();
        assert!((lufs - -20.0).abs() < 0.1, "{lufs} LUFS");
        assert!((l.peak - 0.1).abs() < 1e-3);

        // Same at 44.1 kHz.
        let mut meter = LoudnessMeter::new(2, 44_100);
        meter.add(&sine(0.1, 1000.0, 44_100, 5.0));
        let lufs = meter.loudness().integrated_lufs.unwrap();
        assert!((lufs - -20.0).abs() < 0.1, "{lufs} LUFS");
    }

    #[test]
    fn silence_and_short_audio_have_no_loudness() {
        let mut meter = LoudnessMeter::new(2, 48_000);
        meter.add(&vec![0.0; 96_000]);
        assert_eq!(meter.loudness().integrated_lufs, None);
        let mut meter = LoudnessMeter::new(2, 48_000);
        meter.add(&sine(0.5, 1000.0, 48_000, 0.2));
        assert_eq!(meter.loudness().integrated_lufs, None);
    }

    #[test]
    fn leveling_and_normalize_gains() {
        let l = Loudness {
            integrated_lufs: Some(-26.0),
            peak: 0.25,
        };
        let leveling = AudioEffects {
            leveling: Some(Leveling { target_lufs: -16.0 }),
            ..Default::default()
        };
        assert!((l.gain_db(&leveling) - 10.0).abs() < 1e-4);
        let normalize = AudioEffects {
            normalize: Some(Normalize { peak_db: -1.0 }),
            ..Default::default()
        };
        // Peak 0.25 is -12.04 dBFS.
        assert!((l.gain_db(&normalize) - 11.041).abs() < 1e-3);
        let both = AudioEffects {
            leveling: Some(Leveling { target_lufs: -10.0 }),
            normalize: Some(Normalize { peak_db: -1.0 }),
            ..Default::default()
        };
        assert!((l.gain_db(&both) - 11.041).abs() < 1e-3, "the peak limits");
        assert_eq!(l.gain_db(&AudioEffects::default()), 0.0);
        let quiet = Loudness {
            integrated_lufs: Some(-70.0),
            peak: 0.001,
        };
        assert_eq!(quiet.gain_db(&leveling), MAX_BOOST_DB);
        let silent = Loudness {
            integrated_lufs: None,
            peak: 0.0,
        };
        assert_eq!(silent.gain_db(&leveling), 0.0);
        assert_eq!(silent.gain_db(&normalize), 0.0);
    }
}
