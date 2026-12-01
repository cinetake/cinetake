//! Audio settings beyond volume: the clip's channel mapping, clip effects (noise
//! removal, voice equalizer, compressor, limiter, loudness leveling, peak
//! normalization) and track ducking.

use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

/// Which channels of its (stereo) source a clip plays on the left and on the right.
///
/// Sources are decoded to stereo first: a mono file plays on both channels already,
/// and a file with more channels is mixed down to left and right. The mapping then
/// works on that pair, before the clip's effects.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ChannelMode {
    /// Left plays left, right plays right.
    #[default]
    Stereo,
    /// The left channel plays on both sides (a microphone recorded on the left only).
    LeftToBoth,
    /// The right channel plays on both sides.
    RightToBoth,
    /// The average of both channels plays on both sides.
    MonoSum,
}

impl ChannelMode {
    pub const ALL: [ChannelMode; 4] = [
        ChannelMode::Stereo,
        ChannelMode::LeftToBoth,
        ChannelMode::RightToBoth,
        ChannelMode::MonoSum,
    ];

    pub fn is_stereo(&self) -> bool {
        *self == ChannelMode::Stereo
    }
}

/// Voice cleanup equalizer: a rumble high-pass and three tone bands (a low shelf at
/// [`Equalizer::LOW_SHELF_HZ`], a peak of adjustable frequency, a high shelf at
/// [`Equalizer::HIGH_SHELF_HZ`]). It runs after the noise removal and before the
/// static gain of leveling or normalization, so these measure the equalized sound.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Equalizer {
    /// Whether the high-pass removes rumble below `high_pass_hz`.
    pub high_pass: bool,
    /// Cutoff of the high-pass (−3 dB), in Hz.
    pub high_pass_hz: f32,
    /// Gain of the low shelf, in dB.
    pub low_db: f32,
    /// Gain of the mid peak, in dB, and its center frequency in Hz.
    pub mid_db: f32,
    pub mid_hz: f32,
    /// Gain of the high shelf, in dB.
    pub high_db: f32,
}

impl Default for Equalizer {
    fn default() -> Self {
        Self {
            high_pass: true,
            high_pass_hz: 80.0,
            low_db: 0.0,
            mid_db: 0.0,
            mid_hz: 2500.0,
            high_db: 0.0,
        }
    }
}

impl Equalizer {
    /// Range of the high-pass cutoff, in Hz.
    pub const HIGH_PASS_HZ: RangeInclusive<f32> = 20.0..=300.0;
    /// Range of the mid peak's center frequency, in Hz.
    pub const MID_HZ: RangeInclusive<f32> = 300.0..=6000.0;
    /// Largest boost or cut of a band, in dB.
    pub const MAX_GAIN_DB: f32 = 12.0;
    /// Corner frequencies of the two shelves, in Hz.
    pub const LOW_SHELF_HZ: f32 = 200.0;
    pub const HIGH_SHELF_HZ: f32 = 8000.0;

    /// The settings within their ranges; a value that is not finite (a hand-edited
    /// file) takes its default.
    pub fn sanitized(&self) -> Self {
        let default = Self::default();
        let within = |value: f32, range: RangeInclusive<f32>, fallback: f32| {
            if value.is_finite() {
                value.clamp(*range.start(), *range.end())
            } else {
                fallback
            }
        };
        let gain = -Self::MAX_GAIN_DB..=Self::MAX_GAIN_DB;
        Self {
            high_pass: self.high_pass,
            high_pass_hz: within(self.high_pass_hz, Self::HIGH_PASS_HZ, default.high_pass_hz),
            low_db: within(self.low_db, gain.clone(), 0.0),
            mid_db: within(self.mid_db, gain.clone(), 0.0),
            mid_hz: within(self.mid_hz, Self::MID_HZ, default.mid_hz),
            high_db: within(self.high_db, gain, 0.0),
        }
    }

    /// Whether it leaves the sound unchanged (no high-pass, every band at 0 dB).
    pub fn is_flat(&self) -> bool {
        let eq = self.sanitized();
        !eq.high_pass && eq.low_db == 0.0 && eq.mid_db == 0.0 && eq.high_db == 0.0
    }
}

/// Reduces steady background noise (hiss, hum, fans).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NoiseRemoval {
    /// 0 = off ..= 1 = full suppression.
    pub amount: f32,
}

impl Default for NoiseRemoval {
    fn default() -> Self {
        Self { amount: 0.8 }
    }
}

/// Evens out loud and quiet passages.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Compressor {
    /// Level above which the gain is reduced, in dBFS.
    pub threshold_db: f32,
    /// Input-to-output ratio above the threshold (e.g. 4 = 4:1).
    pub ratio: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    /// Gain added after compression, in dB.
    pub makeup_db: f32,
    /// Width of the soft knee around the threshold, in dB (0 = hard knee).
    pub knee_db: f32,
}

impl Default for Compressor {
    fn default() -> Self {
        Self {
            threshold_db: -20.0,
            ratio: 4.0,
            attack_ms: 10.0,
            release_ms: 120.0,
            makeup_db: 6.0,
            knee_db: 6.0,
        }
    }
}

/// Keeps peaks below a ceiling.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Limiter {
    /// Highest output level in dBFS.
    pub ceiling_db: f32,
    pub release_ms: f32,
}

impl Default for Limiter {
    fn default() -> Self {
        Self {
            ceiling_db: -1.0,
            release_ms: 80.0,
        }
    }
}

/// Brings the clip's integrated loudness (EBU R128) to a target.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Leveling {
    /// Target loudness in LUFS (e.g. -16 for online video, -23 for broadcast).
    pub target_lufs: f32,
}

impl Default for Leveling {
    fn default() -> Self {
        Self { target_lufs: -16.0 }
    }
}

/// Scales the clip so that its highest peak reaches a level.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Normalize {
    /// Target peak in dBFS.
    pub peak_db: f32,
}

impl Default for Normalize {
    fn default() -> Self {
        Self { peak_db: -1.0 }
    }
}

/// Audio effects of a clip, applied in this order: noise removal, equalizer, leveling
/// or normalization, compressor, limiter.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioEffects {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub noise_removal: Option<NoiseRemoval>,
    /// Format 46 and later.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub equalizer: Option<Equalizer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leveling: Option<Leveling>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub normalize: Option<Normalize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compressor: Option<Compressor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limiter: Option<Limiter>,
}

impl AudioEffects {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Lowers a track (usually music) while speech plays on tracks without ducking.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ducking {
    /// Gain reduction while speech plays, in dB (positive).
    pub depth_db: f32,
    /// Level of the other tracks above which they count as speech, in dBFS.
    pub threshold_db: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
}

impl Default for Ducking {
    fn default() -> Self {
        Self {
            depth_db: 12.0,
            threshold_db: -40.0,
            attack_ms: 80.0,
            release_ms: 600.0,
        }
    }
}

/// Converts decibels to a linear gain factor.
pub fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// Converts a linear gain factor to decibels (`-inf` for 0).
pub fn gain_to_db(gain: f32) -> f32 {
    20.0 * gain.log10()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decibel_conversions() {
        assert!((db_to_gain(0.0) - 1.0).abs() < 1e-6);
        assert!((db_to_gain(-6.0) - 0.501).abs() < 1e-3);
        assert!((gain_to_db(2.0) - 6.02).abs() < 1e-2);
        assert_eq!(gain_to_db(0.0), f32::NEG_INFINITY);
    }

    #[test]
    fn empty_effects_round_trip() {
        assert_eq!(
            serde_json::to_string(&AudioEffects::default()).unwrap(),
            "{}"
        );
        let effects = AudioEffects {
            noise_removal: Some(NoiseRemoval::default()),
            equalizer: None,
            leveling: Some(Leveling::default()),
            normalize: None,
            compressor: Some(Compressor::default()),
            limiter: Some(Limiter::default()),
        };
        let json = serde_json::to_string(&effects).unwrap();
        assert_eq!(
            serde_json::from_str::<AudioEffects>(&json).unwrap(),
            effects
        );
    }

    #[test]
    fn equalizer_round_trips_and_is_skipped_when_unused() {
        let effects = AudioEffects {
            equalizer: Some(Equalizer {
                high_pass: false,
                high_pass_hz: 120.0,
                low_db: -3.0,
                mid_db: 4.5,
                mid_hz: 3200.0,
                high_db: 2.0,
            }),
            ..Default::default()
        };
        let json = serde_json::to_string(&effects).unwrap();
        assert!(json.contains("\"equalizer\""), "{json}");
        assert_eq!(
            serde_json::from_str::<AudioEffects>(&json).unwrap(),
            effects
        );
        assert!(
            !serde_json::to_string(&AudioEffects::default())
                .unwrap()
                .contains("equalizer")
        );
        // Missing settings take their defaults.
        let partial: Equalizer = serde_json::from_str(r#"{ "mid_db": 6.0 }"#).unwrap();
        assert_eq!(
            partial,
            Equalizer {
                mid_db: 6.0,
                ..Default::default()
            }
        );
    }

    #[test]
    fn equalizer_settings_are_kept_within_their_ranges() {
        let wild = Equalizer {
            high_pass: true,
            high_pass_hz: 5.0,
            low_db: 40.0,
            mid_db: f32::NAN,
            mid_hz: 20_000.0,
            high_db: f32::NEG_INFINITY,
        };
        assert_eq!(
            wild.sanitized(),
            Equalizer {
                high_pass: true,
                high_pass_hz: 20.0,
                low_db: 12.0,
                mid_db: 0.0,
                mid_hz: 6000.0,
                high_db: 0.0,
            }
        );
        let inside = Equalizer {
            high_pass_hz: 150.0,
            low_db: -12.0,
            ..Default::default()
        };
        assert_eq!(inside.sanitized(), inside);
        assert!(!Equalizer::default().is_flat(), "the high-pass is on");
        assert!(
            Equalizer {
                high_pass: false,
                ..Default::default()
            }
            .is_flat()
        );
    }

    #[test]
    fn channel_modes_serialize_by_name() {
        assert_eq!(ChannelMode::default(), ChannelMode::Stereo);
        for (mode, name) in [
            (ChannelMode::Stereo, "\"Stereo\""),
            (ChannelMode::LeftToBoth, "\"LeftToBoth\""),
            (ChannelMode::RightToBoth, "\"RightToBoth\""),
            (ChannelMode::MonoSum, "\"MonoSum\""),
        ] {
            assert_eq!(serde_json::to_string(&mode).unwrap(), name);
            assert_eq!(serde_json::from_str::<ChannelMode>(name).unwrap(), mode);
        }
    }
}
