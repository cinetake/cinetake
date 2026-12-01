//! Playback speed of a clip's media.

use std::fmt;

use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::time::Time;

/// Millionths per unit speed.
const PPM: i128 = 1_000_000;

/// Playback speed of a clip's media in millionths: 1_000_000 plays at normal speed,
/// 2_000_000 twice as fast (the clip lasts half as long), 0 shows the frame at
/// `source_in` for the whole clip (a still). An integer, so every time mapping is exact
/// integer arithmetic; project files hold the factor (`1.5`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Speed(u32);

impl Speed {
    pub const NORMAL: Speed = Speed(1_000_000);
    pub const STILL: Speed = Speed(0);
    /// 0.1×.
    pub const MIN: Speed = Speed(100_000);
    /// 10×.
    pub const MAX: Speed = Speed(10_000_000);
    /// Faster/Slower steps and the snap points of speed drags.
    pub const STEPS: [Speed; 13] = [
        Speed(100_000),
        Speed(250_000),
        Speed(500_000),
        Speed(750_000),
        Speed(1_000_000),
        Speed(1_250_000),
        Speed(1_500_000),
        Speed(2_000_000),
        Speed(3_000_000),
        Speed(4_000_000),
        Speed(6_000_000),
        Speed(8_000_000),
        Speed(10_000_000),
    ];
    /// Chips in the properties panel and the context menu.
    pub const CHIPS: [Speed; 7] = [
        Speed(250_000),
        Speed(500_000),
        Speed(1_000_000),
        Speed(1_500_000),
        Speed(2_000_000),
        Speed(4_000_000),
        Speed(8_000_000),
    ];

    /// 0 stays [`Speed::STILL`]; anything else is clamped to `MIN..=MAX`.
    pub fn from_ppm(ppm: u32) -> Speed {
        if ppm == 0 {
            Speed::STILL
        } else {
            Speed(ppm.clamp(Self::MIN.0, Self::MAX.0))
        }
    }

    /// From a factor (`1.5` = one and a half times as fast). NaN, infinite or negative
    /// factors give [`Speed::NORMAL`], 0 gives [`Speed::STILL`]; anything else is
    /// rounded to 1 ppm and clamped to `MIN..=MAX`.
    pub fn from_factor(f: f64) -> Speed {
        if !f.is_finite() || f < 0.0 {
            Speed::NORMAL
        } else if f == 0.0 {
            Speed::STILL
        } else {
            let ppm = (f * PPM as f64).round();
            Speed(ppm.clamp(Self::MIN.0 as f64, Self::MAX.0 as f64) as u32)
        }
    }

    /// Typed input: "2", "2x", "2×", "200%", "0,5" (a decimal comma is accepted).
    /// `None` when unparsable or not positive; other values are clamped to `MIN..=MAX`.
    pub fn parse(text: &str) -> Option<Speed> {
        let text = text.trim().replace(',', ".");
        let (number, scale) = if let Some(n) = text.strip_suffix('%') {
            (n, 0.01)
        } else if let Some(n) = text
            .strip_suffix('x')
            .or_else(|| text.strip_suffix('X'))
            .or_else(|| text.strip_suffix('×'))
        {
            (n, 1.0)
        } else {
            (text.as_str(), 1.0)
        };
        let value = number.trim().parse::<f64>().ok()? * scale;
        (value.is_finite() && value > 0.0).then(|| Speed::from_factor(value))
    }

    pub fn ppm(self) -> u32 {
        self.0
    }

    pub fn factor(self) -> f64 {
        self.0 as f64 / PPM as f64
    }

    /// Whether this is [`Speed::NORMAL`] (for `skip_serializing_if`).
    pub fn is_normal(&self) -> bool {
        *self == Speed::NORMAL
    }

    pub fn is_still(self) -> bool {
        self == Speed::STILL
    }

    /// Source length played in timeline length `d`: `floor(d · m / 10⁶)`. Negative
    /// lengths (times before a clip) floor towards −∞.
    pub fn source_len(self, d: Time) -> Time {
        Time(self.source_len_wide(d) as i64)
    }

    pub(crate) fn source_len_wide(self, d: Time) -> i128 {
        (i128::from(d.ticks()) * i128::from(self.0)).div_euclid(PPM)
    }

    /// Shortest timeline length that plays at least `s`: `ceil(s · 10⁶ / m)`. `None`
    /// for [`Speed::STILL`].
    pub fn timeline_len(self, s: Time) -> Option<Time> {
        (!self.is_still()).then(|| Time(ceil_div(i128::from(s.ticks()) * PPM, self.0) as i64))
    }

    pub(crate) fn checked_timeline_len(self, s: Time) -> Option<Time> {
        if self.is_still() {
            return None;
        }
        i64::try_from(ceil_div(i128::from(s.ticks()) * PPM, self.0))
            .ok()
            .map(Time)
    }

    /// `floor(s · 10⁶ / m)`: how far before a clip's start media time `s` earlier
    /// still plays (the longest length `d` whose `source_len(−d)` reaches back at most
    /// `s`). `None` for [`Speed::STILL`].
    pub(crate) fn timeline_len_floor(self, s: Time) -> Option<Time> {
        (!self.is_still()).then(|| {
            let limit = (i128::from(s.ticks()) * PPM).div_euclid(i128::from(self.0));
            Time(limit.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
        })
    }

    /// Longest timeline length whose [`Speed::source_len`] fits into `room`:
    /// `floor(((room + 1) · 10⁶ − 1) / m)`. `None` for [`Speed::STILL`] (no limit).
    pub fn max_timeline_len(self, room: Time) -> Option<Time> {
        (!self.is_still()).then(|| {
            let n = (i128::from(room.ticks()) + 1) * PPM - 1;
            let limit = n.div_euclid(i128::from(self.0));
            Time(limit.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
        })
    }

    /// Speed that plays `source` in `duration`, rounded down to 1 ppm (so it never plays
    /// more than `source`) and clamped to `MIN..=MAX`.
    pub fn fitting(source: Time, duration: Time) -> Speed {
        if duration <= Time::ZERO {
            return Speed::MAX;
        }
        let m = (i128::from(source.ticks().max(0)) * PPM).div_euclid(i128::from(duration.ticks()));
        Speed(m.clamp(i128::from(Self::MIN.0), i128::from(Self::MAX.0)) as u32)
    }

    /// The next of [`Speed::STEPS`] above this speed ([`Speed::MAX`] stays).
    pub fn step_up(self) -> Speed {
        Self::STEPS
            .into_iter()
            .find(|s| *s > self)
            .unwrap_or(Speed::MAX)
    }

    /// The next of [`Speed::STEPS`] below this speed ([`Speed::MIN`] stays).
    pub fn step_down(self) -> Speed {
        Self::STEPS
            .into_iter()
            .rev()
            .find(|s| *s < self)
            .unwrap_or(Speed::MIN)
    }

    /// "2×", "0.5×", "1.43×": at most two decimals, trailing zeros dropped (badges).
    pub fn label(self) -> String {
        let hundredths = (self.0 + 5_000) / 10_000;
        let (whole, part) = (hundredths / 100, hundredths % 100);
        if part == 0 {
            format!("{whole}×")
        } else if part % 10 == 0 {
            format!("{whole}.{}×", part / 10)
        } else {
            format!("{whole}.{part:02}×")
        }
    }
}

impl Default for Speed {
    fn default() -> Self {
        Self::NORMAL
    }
}

/// `ceil(n / d)` for a positive `d`.
fn ceil_div(n: i128, d: u32) -> i128 {
    -(-n).div_euclid(i128::from(d))
}

impl Serialize for Speed {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_f64(self.factor())
    }
}

impl<'de> Deserialize<'de> for Speed {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Factor;

        impl Visitor<'_> for Factor {
            type Value = Speed;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a speed factor")
            }

            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Speed, E> {
                Ok(Speed::from_factor(v))
            }

            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Speed, E> {
                Ok(Speed::from_factor(v as f64))
            }

            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Speed, E> {
                Ok(Speed::from_factor(v as f64))
            }

            // Anything else a hand-edited file may hold plays at normal speed.
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Speed, E> {
                Ok(Speed::parse(v).unwrap_or(Speed::NORMAL))
            }

            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Speed, E> {
                Ok(Speed::NORMAL)
            }

            fn visit_unit<E: de::Error>(self) -> Result<Speed, E> {
                Ok(Speed::NORMAL)
            }

            fn visit_none<E: de::Error>(self) -> Result<Speed, E> {
                Ok(Speed::NORMAL)
            }
        }

        deserializer.deserialize_any(Factor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Holder {
        #[serde(default, skip_serializing_if = "Speed::is_normal")]
        speed: Speed,
    }

    fn load(json: &str) -> Speed {
        serde_json::from_str::<Holder>(json).unwrap().speed
    }

    #[test]
    fn serde_holds_the_factor_and_never_fails_on_numbers() {
        assert_eq!(load("{}"), Speed::NORMAL, "a missing field");
        assert_eq!(load(r#"{"speed": 1.5}"#).ppm(), 1_500_000);
        assert_eq!(load(r#"{"speed": 2}"#).ppm(), 2_000_000);
        assert_eq!(load(r#"{"speed": 0}"#), Speed::STILL);
        assert_eq!(load(r#"{"speed": 0.0}"#), Speed::STILL);
        assert_eq!(load(r#"{"speed": 0.05}"#), Speed::MIN);
        assert_eq!(load(r#"{"speed": 12}"#), Speed::MAX);
        assert_eq!(load(r#"{"speed": -1}"#), Speed::NORMAL);
        assert_eq!(load(r#"{"speed": null}"#), Speed::NORMAL);
        assert_eq!(load(r#"{"speed": "fast"}"#), Speed::NORMAL);
        assert_eq!(Speed::from_factor(f64::NAN), Speed::NORMAL);
        assert_eq!(Speed::from_factor(f64::INFINITY), Speed::NORMAL);
        assert_eq!(Speed::from_factor(-1.0), Speed::NORMAL);
        assert_eq!(Speed::from_factor(1e-9), Speed::MIN, "tiny but not still");

        let json = |speed| serde_json::to_string(&Holder { speed }).unwrap();
        assert_eq!(json(Speed::NORMAL), "{}", "normal speed is not written");
        assert_eq!(json(Speed::from_ppm(1_500_000)), r#"{"speed":1.5}"#);
        assert_eq!(json(Speed::STILL), r#"{"speed":0.0}"#);
        // Every speed of 1 ppm resolution loads back exactly.
        for ppm in [
            100_000, 333_333, 999_999, 1_000_001, 1_428_571, 9_999_999, 10_000_000,
        ] {
            let speed = Speed::from_ppm(ppm);
            assert_eq!(load(&json(speed)), speed, "{ppm}");
        }
    }

    #[test]
    fn from_ppm_keeps_stills_and_clamps() {
        assert_eq!(Speed::from_ppm(0), Speed::STILL);
        assert_eq!(Speed::from_ppm(1), Speed::MIN);
        assert_eq!(Speed::from_ppm(u32::MAX), Speed::MAX);
        assert_eq!(Speed::from_ppm(2_000_000).factor(), 2.0);
        assert_eq!(Speed::default(), Speed::NORMAL);
        assert!(Speed::NORMAL.is_normal() && !Speed::NORMAL.is_still());
        assert!(Speed::STILL.is_still());
    }

    #[test]
    fn source_len_floors_also_before_the_clip() {
        let half = Speed::from_ppm(500_000);
        let double = Speed::from_ppm(2_000_000);
        let third = Speed::from_ppm(333_333);
        assert_eq!(half.source_len(Time(3)), Time(1));
        assert_eq!(half.source_len(Time(-3)), Time(-2));
        assert_eq!(double.source_len(Time(-3)), Time(-6));
        assert_eq!(third.source_len(Time(10)), Time(3));
        assert_eq!(third.source_len(Time(-1)), Time(-1));
        assert_eq!(Speed::STILL.source_len(Time(1_000)), Time::ZERO);
        assert_eq!(Speed::STILL.source_len(Time(-1_000)), Time::ZERO);
        assert_eq!(Speed::NORMAL.source_len(Time(-7)), Time(-7));
        // 400 hours at 10× stay far within i128 and give the exact product.
        let long = Time::from_seconds(400.0 * 3600.0);
        assert_eq!(Speed::MAX.source_len(long), long * 10);
    }

    const SPEEDS: [u32; 7] = [
        100_000, 333_333, 999_999, 1_000_000, 1_000_001, 2_500_000, 10_000_000,
    ];

    #[test]
    fn timeline_len_is_the_shortest_length_that_plays_the_source() {
        for ppm in SPEEDS {
            let speed = Speed::from_ppm(ppm);
            // `source_len` is monotonic: walk the lengths once, counting how far each
            // plays, and check every source length against the first that reaches it.
            let mut d = 0_i64;
            for s in 0..10_000_i64 {
                while speed.source_len(Time(d)) < Time(s) {
                    d += 1;
                }
                assert_eq!(speed.timeline_len(Time(s)), Some(Time(d)), "{ppm} {s}");
            }
        }
        assert_eq!(Speed::STILL.timeline_len(Time(5)), None);
    }

    #[test]
    fn max_timeline_len_is_the_longest_length_within_the_room() {
        for ppm in SPEEDS {
            let speed = Speed::from_ppm(ppm);
            let mut d = 0_i64;
            for room in 0..10_000_i64 {
                while speed.source_len(Time(d + 1)) <= Time(room) {
                    d += 1;
                }
                assert_eq!(
                    speed.max_timeline_len(Time(room)),
                    Some(Time(d)),
                    "{ppm} {room}"
                );
            }
        }
        assert_eq!(Speed::STILL.max_timeline_len(Time(5)), None);
    }

    #[test]
    fn fitting_never_plays_more_than_the_source() {
        for source in [1_i64, 7, 999, 23_520_000, 705_600_000, 7_056_000_001] {
            for duration in [1_i64, 3, 1_000, 23_520_000, 352_800_000, 7_056_000_000] {
                let speed = Speed::fitting(Time(source), Time(duration));
                assert!((Speed::MIN..=Speed::MAX).contains(&speed));
                if speed > Speed::MIN {
                    assert!(
                        speed.source_len(Time(duration)) <= Time(source),
                        "{source} in {duration}: {speed:?}"
                    );
                }
            }
        }
        assert_eq!(Speed::fitting(Time(2_000), Time(1_000)).ppm(), 2_000_000);
        assert_eq!(Speed::fitting(Time(1_000), Time(3_000)).ppm(), 333_333);
        assert_eq!(Speed::fitting(Time(1), Time(1_000)), Speed::MIN, "clamped");
        assert_eq!(Speed::fitting(Time(1_000), Time(1)), Speed::MAX, "clamped");
        assert_eq!(Speed::fitting(Time(1_000), Time::ZERO), Speed::MAX);
    }

    #[test]
    fn parsing_typed_speeds() {
        let ppm = |text: &str| Speed::parse(text).map(Speed::ppm);
        assert_eq!(ppm("2"), Some(2_000_000));
        assert_eq!(ppm(" 2x "), Some(2_000_000));
        assert_eq!(ppm("2X"), Some(2_000_000));
        assert_eq!(ppm("2×"), Some(2_000_000));
        assert_eq!(ppm("1.5 ×"), Some(1_500_000));
        assert_eq!(ppm("200%"), Some(2_000_000));
        assert_eq!(ppm("50 %"), Some(500_000));
        assert_eq!(ppm("0,5"), Some(500_000));
        assert_eq!(ppm("0.333333"), Some(333_333));
        assert_eq!(ppm("100"), Some(10_000_000), "clamped");
        assert_eq!(ppm("0.01"), Some(100_000), "clamped");
        assert_eq!(ppm("0"), None);
        assert_eq!(ppm("-2"), None);
        assert_eq!(ppm(""), None);
        assert_eq!(ppm("fast"), None);
        assert_eq!(ppm("x"), None);
        assert_eq!(ppm("inf"), None);
    }

    #[test]
    fn labels_have_at_most_two_decimals() {
        let label = |ppm| Speed::from_ppm(ppm).label();
        assert_eq!(label(2_000_000), "2×");
        assert_eq!(label(500_000), "0.5×");
        assert_eq!(label(250_000), "0.25×");
        assert_eq!(label(1_428_571), "1.43×");
        assert_eq!(label(1_425_000), "1.43×");
        assert_eq!(label(1_004_999), "1×");
        assert_eq!(label(100_000), "0.1×");
        assert_eq!(label(10_000_000), "10×");
        assert_eq!(Speed::STILL.label(), "0×");
    }

    #[test]
    fn steps_up_and_down() {
        assert_eq!(Speed::NORMAL.step_up().ppm(), 1_250_000);
        assert_eq!(Speed::NORMAL.step_down().ppm(), 750_000);
        assert_eq!(Speed::from_ppm(1_100_000).step_up().ppm(), 1_250_000);
        assert_eq!(Speed::from_ppm(1_100_000).step_down(), Speed::NORMAL);
        assert_eq!(Speed::MAX.step_up(), Speed::MAX);
        assert_eq!(Speed::MIN.step_down(), Speed::MIN);
        assert_eq!(Speed::from_ppm(9_000_000).step_up(), Speed::MAX);
        assert_eq!(Speed::from_ppm(120_000).step_down(), Speed::MIN);
        assert!(Speed::STEPS.windows(2).all(|w| w[0] < w[1]));
        assert!(Speed::CHIPS.iter().all(|c| Speed::STEPS.contains(c)));
        assert_eq!(Speed::STEPS[0], Speed::MIN);
        assert_eq!(Speed::STEPS[12], Speed::MAX);
    }
}
