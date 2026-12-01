//! Animatable properties: a base value plus optional keyframes with easing.
//!
//! Keyframe times are relative to the start of the clip that owns the property, so
//! moving a clip on the timeline moves its animation with it.

use serde::{Deserialize, Serialize};

use crate::time::Time;

pub mod crop;

/// How the value travels from a keyframe to the next one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Easing {
    Linear,
    EaseIn,
    EaseOut,
    #[default]
    EaseInOut,
    /// Keeps the value until the next keyframe, then jumps.
    Hold,
}

impl Easing {
    pub const ALL: [Easing; 5] = [
        Easing::Linear,
        Easing::EaseIn,
        Easing::EaseOut,
        Easing::EaseInOut,
        Easing::Hold,
    ];

    /// Maps linear progress `x` in `0..=1` to eased progress.
    pub fn apply(self, x: f32) -> f32 {
        let x = x.clamp(0.0, 1.0);
        match self {
            Easing::Linear => x,
            Easing::EaseIn => x * x * x,
            Easing::EaseOut => 1.0 - (1.0 - x).powi(3),
            Easing::EaseInOut => {
                if x < 0.5 {
                    4.0 * x * x * x
                } else {
                    1.0 - (-2.0 * x + 2.0).powi(3) / 2.0
                }
            }
            Easing::Hold => 0.0,
        }
    }
}

/// Share of a segment's change by which linear pieces that stand in for a part of it
/// may differ from it (see [`Animatable::split_at`]).
pub const SPLIT_TOLERANCE: f64 = 0.02;

/// How long before a cut [`Animatable::cut_out`] holds the value: less than a frame,
/// and far enough from the cut that edits rounding keyframe times (Speed of Range at
/// up to 10×) keep the two keyframes apart.
pub const HOLD_BEFORE_CUT: Time = Time::from_millis(1);

/// Largest difference, as a share of a segment's change, between `easing` over the
/// whole segment and the same easing spread over only its part `from..to` (shares of
/// its length): what keeping the easing on that part alone changes.
fn kept_easing_error(easing: Easing, from: f64, to: f64) -> f64 {
    let progress = |x: f64| f64::from(easing.apply(x as f32));
    let (start, end) = (progress(from), progress(to));
    (1..64)
        .map(|k| {
            let x = f64::from(k) / 64.0;
            let kept = start + (end - start) * progress(x);
            (progress(from + (to - from) * x) - kept).abs()
        })
        .fold(0.0, f64::max)
}

/// Inner times of linear pieces that keep the part `from..to` of a segment eased by
/// `easing` (from `start`, `span` long) within `tolerance` (a share of its change),
/// with keyframes sampled from the curve. For the parts no easing traces: the head of
/// an ease-out and the tail of an ease-in (an ease-out turned around).
fn linear_pieces(
    easing: Easing,
    start: Time,
    span: Time,
    from: Time,
    to: Time,
    tolerance: f64,
) -> Vec<Time> {
    let share = |t: Time| (t - start).ticks() as f64 / span.ticks() as f64;
    let mirrored = easing == Easing::EaseIn;
    let (head, end) = if mirrored {
        (1.0 - share(to), 1.0 - share(from))
    } else {
        (share(from), share(to))
    };
    let ease_out = |x: f64| f64::from(Easing::EaseOut.apply(x as f32));
    // How far the line through the curve's points at `a` and `b` is off it (sampled).
    let off = |a: f64, b: f64| {
        (1..32)
            .map(|k| {
                let w = f64::from(k) / 32.0;
                let line = ease_out(a) + (ease_out(b) - ease_out(a)) * w;
                (ease_out(a + (b - a) * w) - line).abs()
            })
            .fold(0.0, f64::max)
    };
    // A piece `h` long is off by about h²/8 times the curvature, 6(1 − x) in an
    // ease-out: pieces of equal error lie evenly in (1 − x)^(3/2).
    let (y0, y1) = ((1.0 - head).powf(1.5), (1.0 - end).powf(1.5));
    let mut n = ((y0 - y1) * (0.75 / tolerance).sqrt() * 2.0 / 3.0)
        .ceil()
        .max(1.0) as i32;
    let shares = loop {
        let shares: Vec<f64> = (0..=n)
            .map(|k| 1.0 - (y0 - (y0 - y1) * f64::from(k) / f64::from(n)).powf(2.0 / 3.0))
            .collect();
        if shares
            .windows(2)
            .all(|p| off(p[0], p[1]) <= tolerance * 0.9)
        {
            break shares;
        }
        n += 1;
    };
    let mut times: Vec<Time> = shares[1..shares.len() - 1]
        .iter()
        .map(|&x| if mirrored { 1.0 - x } else { x })
        .map(|x| start + Time((x * span.ticks() as f64).round() as i64))
        .filter(|t| from < *t && *t < to)
        .collect();
    times.sort();
    times.dedup();
    times
}

/// Values that can be interpolated.
pub trait Lerp: Copy {
    fn lerp(self, to: Self, t: f32) -> Self;
}

impl Lerp for f32 {
    fn lerp(self, to: Self, t: f32) -> Self {
        self + (to - self) * t
    }
}

impl Lerp for [f32; 2] {
    fn lerp(self, to: Self, t: f32) -> Self {
        [self[0].lerp(to[0], t), self[1].lerp(to[1], t)]
    }
}

impl Lerp for [f32; 4] {
    fn lerp(self, to: Self, t: f32) -> Self {
        [
            self[0].lerp(to[0], t),
            self[1].lerp(to[1], t),
            self[2].lerp(to[2], t),
            self[3].lerp(to[3], t),
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Keyframe<T> {
    /// Time relative to the clip start.
    pub time: Time,
    pub value: T,
    /// Easing of the segment that starts at this keyframe.
    #[serde(default)]
    pub easing: Easing,
}

/// A value that is either constant or animated by keyframes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Animatable<T> {
    /// Used when there are no keyframes.
    pub value: T,
    /// Sorted by time; never two keyframes at the same time.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keyframes: Vec<Keyframe<T>>,
}

impl<T: Lerp + PartialEq> Animatable<T> {
    pub fn constant(value: T) -> Self {
        Self {
            value,
            keyframes: Vec::new(),
        }
    }

    pub fn is_animated(&self) -> bool {
        !self.keyframes.is_empty()
    }

    /// Value at clip-relative time `t`.
    pub fn at(&self, t: Time) -> T {
        let Some(first) = self.keyframes.first() else {
            return self.value;
        };
        if t <= first.time {
            return first.value;
        }
        for pair in self.keyframes.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            if t < b.time {
                let span = (b.time - a.time).ticks() as f64;
                let x = ((t - a.time).ticks() as f64 / span) as f32;
                return a.value.lerp(b.value, a.easing.apply(x));
            }
        }
        self.keyframes.last().expect("non-empty").value
    }

    /// Sets the value at `t`: updates/creates a keyframe when animated (or when
    /// `force_keyframe`), otherwise changes the constant value.
    pub fn set_at(&mut self, t: Time, value: T, force_keyframe: bool) {
        if !self.is_animated() && !force_keyframe {
            self.value = value;
            return;
        }
        match self.keyframes.iter_mut().find(|k| k.time == t) {
            Some(k) => k.value = value,
            None => {
                self.keyframes.push(Keyframe {
                    time: t,
                    value,
                    easing: Easing::default(),
                });
                self.keyframes.sort_by_key(|k| k.time);
            }
        }
    }

    /// Adds a keyframe holding the current value at `t` (no-op if one exists).
    pub fn add_keyframe(&mut self, t: Time) {
        if self.keyframes.iter().any(|k| k.time == t) {
            return;
        }
        let value = self.at(t);
        self.set_at(t, value, true);
    }

    pub fn remove_keyframe(&mut self, t: Time) -> bool {
        let before = self.keyframes.len();
        let value_at_t = self.at(t);
        self.keyframes.retain(|k| k.time != t);
        if self.keyframes.is_empty() && before > 0 {
            // Keep the last animated value as the constant value.
            self.value = value_at_t;
        }
        self.keyframes.len() != before
    }

    pub fn has_keyframe_at(&self, t: Time) -> bool {
        self.keyframes.iter().any(|k| k.time == t)
    }

    /// Adds a keyframe holding the value at `t` (no-op if one exists) and keeps the
    /// curve: the two parts of the segment it splits trace it exactly when it is linear
    /// or held, at the head of an ease-in and at the tail of an ease-out; an ease-in-out
    /// is an ease-in up to its middle and an ease-out after it (split there first when
    /// `t` is not its middle). A part that no easing traces (the head of an ease-out,
    /// the tail of an ease-in) keeps the segment's easing when that stays within
    /// [`SPLIT_TOLERANCE`] of the segment's change, and otherwise gets linear pieces
    /// through keyframes sampled from the curve, as many as that tolerance needs.
    pub fn split_at(&mut self, t: Time) {
        self.split(t, true, true, SPLIT_TOLERANCE);
    }

    /// [`Animatable::split_at`] keeping the curve over the head of the split segment
    /// (up to `t`) only when `head` and over its tail only when `tail`; a part that is
    /// not kept keeps the segment's easing. `tolerance` is a share of the segment's
    /// change.
    fn split(&mut self, t: Time, head: bool, tail: bool, tolerance: f64) {
        if self.has_keyframe_at(t) {
            return;
        }
        let i = self.keyframes.partition_point(|k| k.time < t);
        let (Some(prev), Some(b)) = (i.checked_sub(1), self.keyframes.get(i).copied()) else {
            // After the last keyframe or before the first: the value stays the same.
            let easing = i
                .checked_sub(1)
                .map_or(Easing::default(), |prev| self.keyframes[prev].easing);
            let value = self.at(t);
            self.keyframes.insert(
                i,
                Keyframe {
                    time: t,
                    value,
                    easing,
                },
            );
            return;
        };
        let a = self.keyframes[prev];
        let span = b.time - a.time;
        let middle = a.time + span / 2;
        let share = |t: Time| (t - a.time).ticks() as f64 / span.ticks() as f64;
        // The easings that trace the head and the tail exactly, if any.
        let (head_easing, tail_easing) = match a.easing {
            Easing::EaseIn => (Some(Easing::EaseIn), None),
            Easing::EaseOut => (None, Some(Easing::EaseOut)),
            Easing::EaseInOut => (
                (t <= middle).then_some(Easing::EaseIn),
                (t >= middle).then_some(Easing::EaseOut),
            ),
            easing => (Some(easing), Some(easing)),
        };
        // Whether a part that is kept needs other keyframes: no easing traces it, it
        // changes the value, and the segment's easing spread over it alone is too far
        // off (sampled, hence the margin).
        let pieced = |keep: bool, exact: Option<Easing>, from: f64, to: f64| {
            keep && exact.is_none()
                && a.value != b.value
                && kept_easing_error(a.easing, from, to) > tolerance * 0.8
        };
        let (head_pieced, tail_pieced) = (
            pieced(head, head_easing, 0.0, share(t)),
            pieced(tail, tail_easing, share(t), 1.0),
        );
        if a.easing == Easing::EaseInOut && (head_pieced || tail_pieced) {
            // Its halves each change the value half as much.
            self.split(middle, true, true, tolerance);
            self.split(t, head, tail, tolerance * 2.0);
            return;
        }
        let pieces = |pieced: bool, from: Time, to: Time| {
            if pieced {
                linear_pieces(a.easing, a.time, span, from, to, tolerance)
            } else {
                Vec::new()
            }
        };
        let easing = |exact: Option<Easing>, pieced: bool| {
            exact.unwrap_or(if pieced { Easing::Linear } else { a.easing })
        };
        let sampled = |time: Time, easing: Easing| Keyframe {
            time,
            value: self.at(time),
            easing,
        };
        let mut added: Vec<Keyframe<T>> = pieces(head_pieced, a.time, t)
            .into_iter()
            .map(|time| sampled(time, Easing::Linear))
            .collect();
        added.push(sampled(t, easing(tail_easing, tail_pieced)));
        added.extend(
            pieces(tail_pieced, t, b.time)
                .into_iter()
                .map(|time| sampled(time, Easing::Linear)),
        );
        self.keyframes[prev].easing = easing(head_easing, head_pieced);
        self.keyframes.splice(i..i, added);
    }

    /// Prepares removing the time `from..to` when keyframes lie in it (they then
    /// collapse onto `from` and later ones move back by `to − from`, see
    /// [`Animatable::map_times`]), so the curve goes on from `from` with the value it
    /// had at `to`, as if the time had been cut out: a keyframe at `to` keeps the curve
    /// after it, and one that holds the value [`HOLD_BEFORE_CUT`] before `from` (or the
    /// last keyframe within that time) keeps the curve before it. Where they split a
    /// segment, the curve stays within [`SPLIT_TOLERANCE`] of its change (see
    /// [`Animatable::split_at`]); the hold changes the last millisecond before the cut
    /// by as much as the curve moves in a millisecond. Without keyframes in that time
    /// the curve stays as it is: the segment across it just gets shorter, the inverse
    /// of inserting time there.
    pub fn cut_out(&mut self, from: Time, to: Time) {
        self.cut_out_with_tolerance(from, to, SPLIT_TOLERANCE);
    }

    fn cut_out_with_tolerance(&mut self, from: Time, to: Time, tolerance: f64) {
        let Some(first) = self
            .keyframes
            .iter()
            .position(|k| from <= k.time && k.time < to)
        else {
            return;
        };
        let (first, earlier) = (self.keyframes[first], first > 0);
        self.split(to, false, true, tolerance);
        // The curve before `from` leads to (or, without a keyframe before it, holds)
        // the first keyframe in the time, which the value at `to` replaces.
        if first.value == self.at(to) && (first.time == from || !earlier) {
            return;
        }
        let before = from - HOLD_BEFORE_CUT;
        let last = self.keyframes.partition_point(|k| k.time < from);
        let held = match last.checked_sub(1) {
            Some(last) if self.keyframes[last].time >= before => last,
            _ => {
                self.split(before, true, false, tolerance);
                self.keyframes.partition_point(|k| k.time < before)
            }
        };
        self.keyframes[held].easing = Easing::Hold;
    }

    /// Shifts all keyframes by `delta` (used when the owning clip's start moves).
    ///
    /// Keyframes that end up outside the clip are kept: the curve inside the clip stays
    /// exactly the same, and extending the clip again restores the animation.
    pub fn shift(&mut self, delta: Time) {
        for k in &mut self.keyframes {
            k.time += delta;
        }
    }

    /// Moves every keyframe to time `f(time)`, with `f` monotonic (used when the owning
    /// clip plays at another speed). Keyframes that land on the same time merge; the
    /// later one is kept.
    pub fn map_times(&mut self, f: impl Fn(Time) -> Time) {
        let mut mapped: Vec<Keyframe<T>> = Vec::with_capacity(self.keyframes.len());
        for k in &self.keyframes {
            let k = Keyframe {
                time: f(k.time),
                ..*k
            };
            match mapped.last_mut() {
                Some(last) if last.time == k.time => *last = k,
                _ => mapped.push(k),
            }
        }
        self.keyframes = mapped;
    }
}

impl<T: Lerp + PartialEq + Default> Default for Animatable<T> {
    fn default() -> Self {
        Self::constant(T::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: f64) -> Time {
        Time::from_seconds(v)
    }

    #[test]
    fn easing_reference_values() {
        assert_eq!(Easing::Linear.apply(0.25), 0.25);
        assert!((Easing::EaseIn.apply(0.5) - 0.125).abs() < 1e-6);
        assert!((Easing::EaseOut.apply(0.5) - 0.875).abs() < 1e-6);
        assert!((Easing::EaseInOut.apply(0.5) - 0.5).abs() < 1e-6);
        assert!((Easing::EaseInOut.apply(0.25) - 0.0625).abs() < 1e-6);
        for e in Easing::ALL {
            assert_eq!(e.apply(0.0), 0.0, "{e:?}");
            if e != Easing::Hold {
                assert!((e.apply(1.0) - 1.0).abs() < 1e-6, "{e:?}");
            }
        }
    }

    #[test]
    fn constant_and_keyframed_evaluation() {
        let mut a = Animatable::constant(1.0f32);
        assert_eq!(a.at(s(5.0)), 1.0);
        a.set_at(s(1.0), 0.0, true);
        a.set_at(s(3.0), 10.0, true);
        a.keyframes[0].easing = Easing::Linear;
        assert_eq!(a.at(Time::ZERO), 0.0, "before the first keyframe");
        assert_eq!(a.at(s(2.0)), 5.0);
        assert_eq!(a.at(s(9.0)), 10.0, "after the last keyframe");
        a.keyframes[0].easing = Easing::Hold;
        assert_eq!(a.at(s(2.9)), 0.0);
        assert_eq!(a.at(s(3.0)), 10.0);
    }

    #[test]
    fn set_at_edits_existing_keyframes() {
        let mut a = Animatable::constant([0.0f32, 0.0]);
        a.set_at(s(1.0), [5.0, 5.0], false);
        assert_eq!(a.value, [5.0, 5.0]);
        assert!(!a.is_animated());
        a.add_keyframe(s(0.0));
        a.set_at(s(2.0), [10.0, 0.0], false);
        assert_eq!(a.keyframes.len(), 2);
        a.set_at(s(2.0), [20.0, 0.0], false);
        assert_eq!(a.keyframes.len(), 2);
        assert_eq!(a.at(s(2.0)), [20.0, 0.0]);
    }

    #[test]
    fn removing_the_last_keyframe_keeps_its_value() {
        let mut a = Animatable::constant(1.0f32);
        a.set_at(s(1.0), 0.5, true);
        assert!(a.remove_keyframe(s(1.0)));
        assert!(!a.is_animated());
        assert_eq!(a.value, 0.5);
        assert!(!a.remove_keyframe(s(1.0)));
    }

    #[test]
    fn shift_keeps_the_curve() {
        let mut a = Animatable::constant(0.0f32);
        a.set_at(s(1.0), 1.0, true);
        a.set_at(s(4.0), 4.0, true);
        let before = a.at(s(3.0));
        // Trimming 2 s off the start moves keyframes 2 s earlier.
        a.shift(s(-2.0));
        assert_eq!(a.keyframes[0].time, s(-1.0));
        assert_eq!(a.at(s(1.0)), before);
    }

    #[test]
    fn map_times_scales_and_merges_keyframes() {
        let mut a = Animatable::constant(0.0f32);
        a.set_at(s(1.0), 1.0, true);
        a.set_at(s(1.5), 2.0, true);
        a.set_at(s(4.0), 4.0, true);
        a.keyframes[0].easing = Easing::Linear;
        // Twice as fast: every keyframe at half its time, values and easing kept.
        a.map_times(|t| t / 2);
        let times: Vec<Time> = a.keyframes.iter().map(|k| k.time).collect();
        assert_eq!(times, [s(0.5), s(0.75), s(2.0)]);
        assert_eq!(a.keyframes[0].easing, Easing::Linear);
        assert_eq!(a.at(s(2.0)), 4.0);
        // Keyframes that land on the same time merge into the later one.
        a.map_times(|t| t.min(s(0.75)));
        assert_eq!(a.keyframes.len(), 2);
        assert_eq!(a.keyframes[1].value, 4.0);
        assert_eq!(a.keyframes[1].time, s(0.75));
    }

    /// Values of `a` at 0.0 s, 0.1 s, … up to `end`.
    fn samples(a: &Animatable<f32>, end: f64) -> Vec<f32> {
        (0..=(end * 10.0).round() as i64)
            .map(|i| a.at(s(i as f64 / 10.0)))
            .collect()
    }

    fn near(a: &[f32], b: &[f32]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5)
    }

    #[test]
    fn split_at_keeps_the_curve_where_the_easing_allows() {
        for easing in Easing::ALL {
            for at in [0.5, 1.25, 1.9, 2.0, 2.75, 3.5] {
                let mut a = Animatable::constant(0.0f32);
                a.set_at(s(1.0), 2.0, true);
                a.set_at(s(3.0), 6.0, true);
                a.keyframes[0].easing = easing;
                let before = samples(&a, 4.0);
                a.split_at(s(at));
                assert!(a.has_keyframe_at(s(at)), "{easing:?} {at}");
                let after = samples(&a, 4.0);
                // Linear and held curves split anywhere, ease-in-out into ease-in and
                // ease-out at its middle; outside the keyframes the value is constant.
                let exact = !(1.0..3.0).contains(&at)
                    || match easing {
                        Easing::Linear | Easing::Hold => true,
                        Easing::EaseInOut => at == 2.0,
                        Easing::EaseIn | Easing::EaseOut => false,
                    };
                if exact {
                    assert!(
                        near(&before, &after),
                        "{easing:?} {at}: {before:?} {after:?}"
                    );
                }
                // Elsewhere linear pieces stand in for what no easing traces, within
                // the tolerance of the segment's change (4).
                let tolerance = 4.0 * SPLIT_TOLERANCE as f32 + 1e-5;
                for (b, a) in before.iter().zip(&after) {
                    assert!((b - a).abs() <= tolerance, "{easing:?} {at}: {b} {a}");
                }
                assert!(
                    a.keyframes.len() <= 10,
                    "{easing:?} {at}: {:?}",
                    a.keyframes
                );
                // Splitting again changes nothing.
                a.split_at(s(at));
                assert_eq!(samples(&a, 4.0), after);
            }
        }
        // The head of an ease-in and the tail of an ease-out stay exact, and so does
        // the half of an ease-in-out the split lies in.
        for (easing, at, from, to) in [
            (Easing::EaseIn, 1.5, 0.0, 1.5),
            (Easing::EaseOut, 1.5, 1.5, 4.0),
            (Easing::EaseInOut, 1.5, 0.0, 1.5),
            (Easing::EaseInOut, 2.5, 2.5, 4.0),
        ] {
            let mut a = Animatable::constant(0.0f32);
            a.set_at(s(1.0), 2.0, true);
            a.set_at(s(3.0), 6.0, true);
            a.keyframes[0].easing = easing;
            let part = |a: &Animatable<f32>| -> Vec<f32> {
                (0..=10)
                    .map(|i| a.at(s(from + (to - from) * i as f64 / 10.0)))
                    .collect()
            };
            let before = part(&a);
            a.split_at(s(at));
            assert!(near(&before, &part(&a)), "{easing:?} {at}");
        }
    }

    #[test]
    fn cut_out_keeps_the_curve_on_both_sides() {
        let mut a = Animatable::constant(0.0f32);
        for (t, v) in [(0.5, 0.4), (2.0, 1.0), (2.6, 0.7), (5.0, 0.0)] {
            a.set_at(s(t), v, true);
        }
        let old = a.clone();
        // Removing 2 s..4 s: keyframes in it collapse onto 2 s, later ones move back.
        a.cut_out(s(2.0), s(4.0));
        a.map_times(|t| {
            if t >= s(4.0) {
                t - s(2.0)
            } else {
                t.min(s(2.0))
            }
        });
        // The curve before the cut holds a millisecond early: it is off by at most what
        // it moves in that time (here 0.6 in 1.5 s, at most 1.5 times as fast).
        for i in 0..=60 {
            let t = s(i as f64 / 10.0);
            let was = if t < s(2.0) {
                old.at(t)
            } else {
                old.at(t + s(2.0))
            };
            assert!((a.at(t) - was).abs() < 1e-3, "{t:?}");
        }
        // Without keyframes in the removed time the segment across it gets shorter.
        let mut a = old.clone();
        a.cut_out(s(3.0), s(4.0));
        assert_eq!(a, old);
    }

    #[test]
    fn cut_out_keeps_eased_curves_within_the_tolerance() {
        // Cuts inside the segments before and after the removed time (its first keyframe
        // after its start, its end in the first half of a segment, and so on) for every
        // easing: the curve stays what it was on both sides.
        for easing in Easing::ALL {
            for (from, to) in [
                (0.5, 2.0),
                (0.8, 2.0),
                (0.3, 1.2),
                (0.9, 1.1),
                (0.8, 3.9),
                (1.0, 2.5),
                (0.0, 0.5),
            ] {
                let mut a = Animatable::constant(0.0f32);
                for (t, v) in [(0.0, 0.0), (1.0, 0.5), (4.0, 1.0)] {
                    a.set_at(s(t), v, true);
                }
                for k in &mut a.keyframes {
                    k.easing = easing;
                }
                let old = a.clone();
                let (from, to) = (s(from), s(to));
                a.cut_out(from, to);
                assert!(a.keyframes.len() <= 12, "{easing:?}: {:?}", a.keyframes);
                let d = to - from;
                a.map_times(|t| if t >= to { t - d } else { t.min(from) });
                // Both segments change by 0.5.
                let tolerance = 0.5 * SPLIT_TOLERANCE as f32 + 1e-5;
                for i in 0..=600 {
                    let t = s(i as f64 / 100.0);
                    let was = if t < from { old.at(t) } else { old.at(t + d) };
                    let error = (a.at(t) - was).abs();
                    assert!(
                        error <= tolerance,
                        "{easing:?} {from:?}..{to:?} at {t:?}: {error}"
                    );
                }
            }
        }
    }

    #[test]
    fn cut_out_holds_a_millisecond_before_the_cut() {
        // The held keyframe stays apart from the one at the cut when later edits round
        // keyframe times (Speed of Range at up to 10×).
        let mut a = Animatable::constant(0.0f32);
        for (t, v) in [(0.5, 0.0), (2.5, 1.0), (5.0, 0.0)] {
            a.set_at(s(t), v, true);
        }
        for k in &mut a.keyframes {
            k.easing = Easing::Linear;
        }
        let old = a.clone();
        a.cut_out(s(2.0), s(4.0));
        let held = a
            .keyframes
            .iter()
            .find(|k| k.easing == Easing::Hold)
            .unwrap();
        assert_eq!(held.time, s(2.0) - Time::from_millis(1));
        assert_eq!(held.value, old.at(held.time));
        // A keyframe already in that millisecond holds instead.
        let mut a = old.clone();
        a.set_at(s(2.0) - Time::from_millis(1) / 2, 0.7, true);
        a.keyframes[1].easing = Easing::Linear;
        let count = a.keyframes.len();
        a.cut_out(s(2.0), s(4.0));
        assert_eq!(a.keyframes.len(), count + 1, "only the one at the end");
        assert_eq!(a.keyframes[1].easing, Easing::Hold);
    }

    #[test]
    fn serde_skips_empty_keyframes() {
        let a = Animatable::constant(0.5f32);
        assert_eq!(serde_json::to_string(&a).unwrap(), r#"{"value":0.5}"#);
        let back: Animatable<f32> = serde_json::from_str(r#"{"value":0.5}"#).unwrap();
        assert_eq!(back, a);
    }
}
