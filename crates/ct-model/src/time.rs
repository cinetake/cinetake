//! Time representation.
//!
//! All timeline positions and durations are integer ticks of 1/705 600 000 second.
//! That tick rate is divisible by every common video frame rate (including the NTSC
//! rates 24000/1001, 30000/1001 and 60000/1001) and every common audio sample rate
//! (8 kHz … 192 kHz including 44.1 kHz), so frame and sample boundaries are exact
//! integers and repeated edits never accumulate rounding drift.

use std::fmt;
use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

use serde::{Deserialize, Serialize};

/// Ticks per second.
pub const TICKS_PER_SECOND: i64 = 705_600_000;

/// A point in time or a duration, in ticks.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct Time(pub i64);

impl Time {
    pub const ZERO: Time = Time(0);

    /// Whether this is [`Time::ZERO`] (for `skip_serializing_if`).
    pub fn is_zero(&self) -> bool {
        self.0 == 0
    }
    pub const MAX: Time = Time(i64::MAX);

    pub const fn from_ticks(ticks: i64) -> Self {
        Time(ticks)
    }

    pub const fn ticks(self) -> i64 {
        self.0
    }

    pub fn checked_add(self, rhs: Time) -> Option<Time> {
        self.0.checked_add(rhs.0).map(Time)
    }

    pub fn from_seconds(seconds: f64) -> Self {
        Time((seconds * TICKS_PER_SECOND as f64).round() as i64)
    }

    pub fn as_seconds(self) -> f64 {
        self.0 as f64 / TICKS_PER_SECOND as f64
    }

    pub const fn from_millis(ms: i64) -> Self {
        Time(ms * (TICKS_PER_SECOND / 1000))
    }

    pub fn as_millis(self) -> i64 {
        self.0.div_euclid(TICKS_PER_SECOND / 1000)
    }

    /// Converts a rational time base value (e.g. an FFmpeg timestamp `pts * num / den`).
    /// Rounds to the nearest tick.
    pub fn from_rational(value: i64, num: i64, den: i64) -> Self {
        assert!(den != 0, "zero denominator");
        let n = value as i128 * num as i128 * TICKS_PER_SECOND as i128;
        Time(div_round(n, den as i128) as i64)
    }

    /// Like [`Time::from_rational`], but `None` for a zero denominator or a result
    /// outside the tick range instead of a wrapped value (untrusted container clocks).
    pub fn checked_from_rational(value: i64, num: i64, den: i64) -> Option<Self> {
        if den == 0 {
            return None;
        }
        // The first product always fits i128; the tick scale may not.
        let n = (value as i128 * num as i128).checked_mul(TICKS_PER_SECOND as i128)?;
        i64::try_from(div_round(n, den as i128)).ok().map(Time)
    }

    /// Converts to a rational time base value, rounding to the nearest unit.
    pub fn to_rational(self, num: i64, den: i64) -> i64 {
        assert!(num != 0, "zero numerator");
        let n = self.0 as i128 * den as i128;
        div_round(n, num as i128 * TICKS_PER_SECOND as i128) as i64
    }

    /// Converts a sample index at `sample_rate` to time (exact for common rates).
    pub fn from_samples(samples: i64, sample_rate: u32) -> Self {
        Time::from_rational(samples, 1, sample_rate as i64)
    }

    /// Sample index at `sample_rate` (floor).
    pub fn to_samples(self, sample_rate: u32) -> i64 {
        let n = self.0 as i128 * sample_rate as i128;
        n.div_euclid(TICKS_PER_SECOND as i128) as i64
    }

    pub fn abs(self) -> Self {
        Time(self.0.saturating_abs())
    }

    pub fn clamp_min(self, min: Time) -> Self {
        if self < min { min } else { self }
    }

    /// Formats as `H:MM:SS;FF` (hours omitted when zero), the frame part based on `rate`.
    pub fn timecode(self, rate: FrameRate) -> String {
        let negative = self.0 < 0;
        let t = self.abs();
        let total_frames = rate.frame_at(t);
        let fps_rounded = rate.nominal_fps() as i64;
        let seconds_total = t.0 / TICKS_PER_SECOND;
        let frames = total_frames - rate.frame_at(Time(seconds_total * TICKS_PER_SECOND));
        let frames = frames.clamp(0, fps_rounded.max(1) - 1);
        let h = seconds_total / 3600;
        let m = (seconds_total / 60) % 60;
        let s = seconds_total % 60;
        let sign = if negative { "-" } else { "" };
        if h > 0 {
            format!("{sign}{h}:{m:02}:{s:02};{frames:02}")
        } else {
            format!("{sign}{m}:{s:02};{frames:02}")
        }
    }

    /// Parses a time typed by the user, the inverse of [`Time::timecode`] and
    /// [`Time::clock`]: `H:MM:SS;FF`, `M:SS;FF` (frames at `rate`; a fourth `:` field
    /// also counts as frames), `H:MM:SS.mmm`, `M:SS.mmm`, `SS.mmm` or whole seconds.
    /// Only the first field may exceed 59. `None` for anything else, a sign, or a
    /// frame number the rate does not reach within one second.
    pub fn parse_timecode(text: &str, rate: FrameRate) -> Option<Time> {
        fn digits(field: &str) -> Option<u64> {
            (!field.is_empty() && field.bytes().all(|b| b.is_ascii_digit()))
                .then(|| field.parse().ok())
                .flatten()
        }
        let text = text.trim();
        let (clock, frames) = match text.split_once(';') {
            Some((clock, frames)) => (clock, Some(digits(frames)?)),
            None if text.matches(':').count() == 3 => {
                let (clock, frames) = text.rsplit_once(':')?;
                (clock, Some(digits(frames)?))
            }
            None => (text, None),
        };
        let fields: Vec<&str> = clock.split(':').collect();
        if fields.len() > 3 {
            return None;
        }
        let (last, leading) = fields.split_last()?;
        let (whole, fraction) = match last.split_once('.') {
            Some(_) if frames.is_some() => return None,
            Some((whole, fraction)) if fraction.len() <= 9 => {
                (whole, Some((digits(fraction)?, fraction.len() as u32)))
            }
            Some(_) => return None,
            None => (*last, None),
        };
        let mut seconds = digits(whole)?;
        if !leading.is_empty() && seconds > 59 {
            return None;
        }
        let mut scale = 60;
        for (index, field) in leading.iter().rev().enumerate() {
            let value = digits(field)?;
            // Minutes stay below an hour when hours are given.
            if index == 0 && leading.len() == 2 && value > 59 {
                return None;
            }
            seconds = seconds.checked_add(value.checked_mul(scale)?)?;
            scale *= 60;
        }
        let ticks = i64::try_from(seconds).ok()?.checked_mul(TICKS_PER_SECOND)?;
        let second = Time(ticks);
        let time = match (fraction, frames) {
            (Some((value, places)), _) => second.checked_add(Time::checked_from_rational(
                i64::try_from(value).ok()?,
                1,
                10_i64.pow(places),
            )?)?,
            (None, Some(0) | None) => second,
            (None, Some(frame)) => {
                if frame >= u64::from(rate.nominal_fps()) {
                    return None;
                }
                rate.time_of_frame(
                    rate.frame_at(second)
                        .checked_add(i64::try_from(frame).ok()?)?,
                )
            }
        };
        Some(time)
    }

    /// Formats as `M:SS.mmm` / `H:MM:SS.mmm` for display in media lists.
    pub fn clock(self) -> String {
        let negative = self.0 < 0;
        let ms_total = self.abs().as_millis();
        let ms = ms_total % 1000;
        let s_total = ms_total / 1000;
        let h = s_total / 3600;
        let m = (s_total / 60) % 60;
        let s = s_total % 60;
        let sign = if negative { "-" } else { "" };
        if h > 0 {
            format!("{sign}{h}:{m:02}:{s:02}.{ms:03}")
        } else {
            format!("{sign}{m}:{s:02}.{ms:03}")
        }
    }
}

fn div_round(n: i128, d: i128) -> i128 {
    let (n, d) = if d < 0 { (-n, -d) } else { (n, d) };
    if n >= 0 {
        (n + d / 2) / d
    } else {
        -((-n + d / 2) / d)
    }
}

impl Add for Time {
    type Output = Time;
    fn add(self, rhs: Time) -> Time {
        Time(self.0 + rhs.0)
    }
}

impl Sub for Time {
    type Output = Time;
    fn sub(self, rhs: Time) -> Time {
        Time(self.0 - rhs.0)
    }
}

impl AddAssign for Time {
    fn add_assign(&mut self, rhs: Time) {
        self.0 += rhs.0;
    }
}

impl SubAssign for Time {
    fn sub_assign(&mut self, rhs: Time) {
        self.0 -= rhs.0;
    }
}

impl Neg for Time {
    type Output = Time;
    fn neg(self) -> Time {
        Time(-self.0)
    }
}

impl Mul<i64> for Time {
    type Output = Time;
    fn mul(self, rhs: i64) -> Time {
        Time(self.0 * rhs)
    }
}

/// Integer division (truncating toward zero).
impl Div<i64> for Time {
    type Output = Time;
    fn div(self, rhs: i64) -> Time {
        Time(self.0 / rhs)
    }
}

impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.clock())
    }
}

/// A frame rate as an exact rational number of frames per second.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FrameRate {
    pub num: u32,
    pub den: u32,
}

impl FrameRate {
    pub const FPS_23_976: FrameRate = FrameRate::new(24_000, 1001);
    pub const FPS_24: FrameRate = FrameRate::new(24, 1);
    pub const FPS_25: FrameRate = FrameRate::new(25, 1);
    pub const FPS_29_97: FrameRate = FrameRate::new(30_000, 1001);
    pub const FPS_30: FrameRate = FrameRate::new(30, 1);
    pub const FPS_50: FrameRate = FrameRate::new(50, 1);
    pub const FPS_59_94: FrameRate = FrameRate::new(60_000, 1001);
    pub const FPS_60: FrameRate = FrameRate::new(60, 1);
    pub const FPS_120: FrameRate = FrameRate::new(120, 1);

    /// Common rates offered in project settings.
    pub const PRESETS: [FrameRate; 9] = [
        Self::FPS_23_976,
        Self::FPS_24,
        Self::FPS_25,
        Self::FPS_29_97,
        Self::FPS_30,
        Self::FPS_50,
        Self::FPS_59_94,
        Self::FPS_60,
        Self::FPS_120,
    ];

    pub const fn new(num: u32, den: u32) -> Self {
        assert!(num > 0 && den > 0);
        FrameRate { num, den }
    }

    pub fn as_f64(self) -> f64 {
        self.num as f64 / self.den as f64
    }

    /// Rounded frames per second (30 for 29.97).
    pub fn nominal_fps(self) -> u32 {
        ((u64::from(self.num) + u64::from(self.den) / 2) / u64::from(self.den)) as u32
    }

    /// Exact duration of one frame (rounded to the nearest tick for exotic rates).
    pub fn frame_duration(self) -> Time {
        Time::from_rational(1, self.den as i64, self.num as i64)
    }

    /// Start time of frame `index`.
    pub fn time_of_frame(self, index: i64) -> Time {
        let ticks = self.frame_ticks(i128::from(index));
        Time(ticks.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
    }

    pub(crate) fn frame_ticks(self, index: i128) -> i128 {
        div_round(
            index * i128::from(self.den) * i128::from(TICKS_PER_SECOND),
            i128::from(self.num),
        )
    }

    pub(crate) fn frame_index(self, t: Time) -> i128 {
        // Invert the rounding of frame_ticks. A positive half-tick tie rounds
        // away from zero, so it already belongs to the following integer tick.
        let upper = (2 * i128::from(t.0) + 1) * i128::from(self.num) - i128::from(t.0 >= 0);
        upper.div_euclid(2 * i128::from(self.den) * i128::from(TICKS_PER_SECOND))
    }

    /// Last frame whose rounded start is at or before `t`.
    pub fn frame_at(self, t: Time) -> i64 {
        self.frame_index(t)
            .clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
    }

    /// Moves by whole frames while preserving an off-grid playhead's tick offset.
    pub fn offset_frames(self, t: Time, count: i64) -> Time {
        let index = self.frame_index(t);
        let shifted =
            i128::from(t.0) + self.frame_ticks(index + i128::from(count)) - self.frame_ticks(index);
        Time(shifted.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
    }

    /// Snaps `t` to the start of the frame that contains it.
    pub fn snap_floor(self, t: Time) -> Time {
        self.time_of_frame(self.frame_at(t))
    }

    /// Snaps `t` to the start of the first frame that begins at or after it.
    pub fn snap_ceil(self, t: Time) -> Time {
        let floor = self.snap_floor(t);
        if floor == t {
            t
        } else {
            self.time_of_frame(self.frame_at(t).saturating_add(1))
        }
    }

    /// Snaps `t` to the nearest frame boundary.
    pub fn snap_nearest(self, t: Time) -> Time {
        let floor = self.snap_floor(t);
        let next = self.time_of_frame(self.frame_at(t).saturating_add(1));
        if t.0.abs_diff(floor.0) <= next.0.abs_diff(t.0) {
            floor
        } else {
            next
        }
    }

    /// Display label such as "29.97" or "60".
    pub fn label(self) -> String {
        if self.den == 1 {
            format!("{}", self.num)
        } else {
            let v = self.as_f64();
            let s = format!("{v:.3}");
            s.trim_end_matches('0').trim_end_matches('.').to_owned()
        }
    }
}

impl Default for FrameRate {
    fn default() -> Self {
        FrameRate::FPS_30
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tick_rate_divides_common_rates_exactly() {
        for rate in FrameRate::PRESETS {
            let ticks = TICKS_PER_SECOND as i128 * rate.den as i128;
            assert_eq!(ticks % rate.num as i128, 0, "{rate:?}");
        }
        for sr in [
            8000, 11025, 16000, 22050, 24000, 32000, 44100, 48000, 88200, 96000, 176400, 192000,
        ] {
            assert_eq!(TICKS_PER_SECOND % sr, 0, "{sr}");
        }
    }

    #[test]
    fn frame_durations_reference_values() {
        assert_eq!(FrameRate::FPS_30.frame_duration().ticks(), 23_520_000);
        assert_eq!(FrameRate::FPS_25.frame_duration().ticks(), 28_224_000);
        assert_eq!(FrameRate::FPS_60.frame_duration().ticks(), 11_760_000);
        // 1001/30000 s = 23 543 520 ticks exactly.
        assert_eq!(FrameRate::FPS_29_97.frame_duration().ticks(), 23_543_520);
        assert_eq!(FrameRate::FPS_23_976.frame_duration().ticks(), 29_429_400);
    }

    #[test]
    fn frame_index_roundtrip_has_no_drift() {
        for rate in FrameRate::PRESETS
            .into_iter()
            .chain([FrameRate::new(29, 1), FrameRate::new(101, 3)])
        {
            for index in [
                -107_892_i64,
                -3,
                -1,
                0,
                1,
                2,
                59,
                1_000,
                107_892,
                10_000_000,
            ] {
                let t = rate.time_of_frame(index);
                assert_eq!(rate.frame_at(t), index, "{rate:?} {index}");
                // One tick before the frame start belongs to the previous frame.
                assert_eq!(rate.frame_at(t - Time(1)), index - 1);
                assert_eq!(rate.snap_floor(t), t);
                assert_eq!(rate.snap_ceil(t), t);
            }
        }
    }

    #[test]
    fn ntsc_hour_is_exact() {
        // One hour of 29.97 fps contains exactly 107 892 frames (rounded down).
        let hour = Time::from_seconds(3600.0);
        assert_eq!(FrameRate::FPS_29_97.frame_at(hour), 107_892);
    }

    #[test]
    fn rational_conversions() {
        // FFmpeg-style timestamp: pts 90000 in a 1/90000 time base = 1 s.
        assert_eq!(
            Time::from_rational(90_000, 1, 90_000),
            Time(TICKS_PER_SECOND)
        );
        assert_eq!(Time(TICKS_PER_SECOND).to_rational(1, 90_000), 90_000);
        assert_eq!(Time::from_rational(-1, 1, 1000), Time::from_millis(-1));
        assert_eq!(Time::from_millis(1500).to_rational(1, 1000), 1500);
    }

    #[test]
    fn checked_rational_conversion_refuses_instead_of_wrapping() {
        assert_eq!(
            Time::checked_from_rational(90_000, 1, 90_000),
            Some(Time(TICKS_PER_SECOND))
        );
        assert_eq!(
            Time::checked_from_rational(-1, 1, 1000),
            Some(Time::from_millis(-1))
        );
        // ~146 years of FFmpeg microseconds fit; ~4.6e12 seconds do not.
        assert!(Time::checked_from_rational(4_600_000_000_000_000, 1, 1_000_000).is_some());
        assert_eq!(
            Time::checked_from_rational(i64::MAX / 2, 1, 1_000_000),
            None,
            "the unchecked conversion would wrap this to a garbage tick value"
        );
        assert_eq!(Time::checked_from_rational(i64::MIN, 1, 1), None);
        assert_eq!(Time::checked_from_rational(i64::MAX, i64::MAX, 1), None);
        assert_eq!(Time::checked_from_rational(1, 1, 0), None);
    }

    #[test]
    fn sample_conversions() {
        assert_eq!(Time::from_samples(48_000, 48_000), Time(TICKS_PER_SECOND));
        assert_eq!(Time::from_samples(44_100, 44_100), Time(TICKS_PER_SECOND));
        assert_eq!(Time(TICKS_PER_SECOND / 2).to_samples(44_100), 22_050);
        assert_eq!(Time::from_samples(1, 44_100).ticks(), 16_000);
    }

    #[test]
    fn snapping() {
        let r = FrameRate::FPS_30;
        let fd = r.frame_duration();
        assert_eq!(r.snap_floor(fd + Time(5)), fd);
        assert_eq!(r.snap_nearest(fd + Time(5)), fd);
        assert_eq!(r.snap_nearest(fd + fd - Time(5)), fd + fd);
        assert_eq!(r.snap_ceil(fd + Time(5)), fd + fd);
        assert_eq!(r.snap_ceil(fd), fd, "a boundary stays");
        assert_eq!(r.snap_ceil(Time(-5)), Time::ZERO);
        for rate in FrameRate::PRESETS {
            for t in [Time(1), Time(23_543_519), Time(705_600_001)] {
                let ceil = rate.snap_ceil(t);
                assert!(
                    ceil >= t && ceil - t < rate.frame_duration(),
                    "{rate:?} {t:?}"
                );
                assert_eq!(rate.snap_floor(ceil), ceil);
            }
        }
    }

    #[test]
    fn timecode_formatting() {
        let r = FrameRate::FPS_30;
        assert_eq!(Time::ZERO.timecode(r), "0:00;00");
        assert_eq!(r.time_of_frame(29).timecode(r), "0:00;29");
        assert_eq!(r.time_of_frame(30).timecode(r), "0:01;00");
        assert_eq!(Time::from_seconds(3723.5).timecode(r), "1:02:03;15");
        assert_eq!((-Time::from_seconds(1.0)).timecode(r), "-0:01;00");
    }

    #[test]
    fn typed_timecodes_parse_back_to_their_time() {
        let parse = |text| Time::parse_timecode(text, FrameRate::FPS_30);
        for rate in [FrameRate::FPS_30, FrameRate::new(30_000, 1_001)] {
            for frame in [0, 1, 29, 30, 31, 1799, 108_015] {
                let time = rate.time_of_frame(frame);
                assert_eq!(
                    Time::parse_timecode(&time.timecode(rate), rate),
                    Some(time),
                    "{} at {}",
                    time.timecode(rate),
                    rate.label()
                );
            }
        }
        assert_eq!(parse("1:02:03;15"), Some(Time::from_seconds(3723.5)));
        assert_eq!(parse("1:02:03:15"), Some(Time::from_seconds(3723.5)));
        assert_eq!(parse(" 1:23.456 "), Some(Time::from_millis(83_456)));
        assert_eq!(parse("1:01:01.000"), Some(Time::from_seconds(3661.0)));
        assert_eq!(parse("90"), Some(Time::from_seconds(90.0)));
        assert_eq!(parse("75:00"), Some(Time::from_seconds(4500.0)));
        assert_eq!(parse("2.5"), Some(Time::from_seconds(2.5)));
        assert_eq!(parse("0:05;00"), Some(Time::from_seconds(5.0)));
        for bad in [
            "",
            "-1",
            "+1",
            "1:60",
            "1:60:00",
            "0:01;30",
            "1:2:3:4:5",
            "a",
            "1:",
            ":1",
            "1.2.3",
            "1;2.5",
            "1:00.0000000001",
            "0:00;x",
        ] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn clock_formatting() {
        assert_eq!(Time(i64::MIN).clock(), format!("-{}", Time::MAX.clock()));
        assert_eq!(
            Time(i64::MIN).timecode(FrameRate::FPS_30),
            format!("-{}", Time::MAX.timecode(FrameRate::FPS_30))
        );
        assert_eq!(Time::from_millis(83_456).clock(), "1:23.456");
        assert_eq!(Time::from_seconds(3600.0 + 61.0).clock(), "1:01:01.000");
    }

    #[test]
    fn frame_rate_labels() {
        assert_eq!(FrameRate::FPS_29_97.label(), "29.97");
        assert_eq!(FrameRate::FPS_23_976.label(), "23.976");
        assert_eq!(FrameRate::FPS_60.label(), "60");
        assert_eq!(FrameRate::FPS_29_97.nominal_fps(), 30);
    }

    #[test]
    fn serde_is_transparent() {
        let json = serde_json::to_string(&Time(42)).unwrap();
        assert_eq!(json, "42");
        let back: Time = serde_json::from_str(&json).unwrap();
        assert_eq!(back, Time(42));
    }
}
