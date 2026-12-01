//! Bounded resampling of only the nonlinear pieces cut by a timeline time edit.

use super::{CameraError, CameraView, CompositionCamera, MAX_KEYS};
use crate::{Easing, Keyframe, Lerp, Time};
use std::ops::Range;

// At the largest supported canvas, including the 20x minimum view. This exceeds
// the f32 interpolation floor, unlike a tiny normalized epsilon. Each candidate
// is checked at 15 inner points; recursion and output count have independent caps.
const PIXEL_ERROR: f64 = 0.09375;
const MAX_DEPTH: u8 = 24;

#[derive(Clone, Copy)]
enum Edit {
    Cut(Time, Time),
    Insert(Time, Time),
    Scale(Time, Time, Time),
    Window(Time, Time),
}

#[derive(Clone)]
struct Piece {
    source: Range<Time>,
    output: Range<Time>,
    easing: Option<Easing>,
    clock: Option<ScaleClock>,
}

#[derive(Clone, Copy)]
struct ScaleClock {
    start: Time,
    end: Time,
    length: Time,
}

impl ScaleClock {
    // Clip source clocks floor; use the same convention, with the exact global
    // range ratio. Rounded key positions must never become new source origins.
    fn source(self, at: Time) -> Time {
        if at <= self.start {
            return at;
        }
        if at >= self.start + self.length {
            return at + (self.end - self.start - self.length);
        }
        let n = i128::from((at - self.start).ticks()) * i128::from((self.end - self.start).ticks());
        self.start + Time((n / i128::from(self.length.ticks())) as i64)
    }

    fn first_output_at(self, source: Time) -> Result<Time, CameraError> {
        if source <= self.start {
            return Ok(source);
        }
        if source >= self.end {
            return checked(
                i128::from(source.ticks()) + i128::from(self.length.ticks())
                    - i128::from((self.end - self.start).ticks()),
            );
        }
        let n = i128::from((source - self.start).ticks()) * i128::from(self.length.ticks());
        let d = i128::from((self.end - self.start).ticks());
        checked(i128::from(self.start.ticks()) + (n + d - 1) / d)
    }
}

impl CompositionCamera {
    pub fn delete_range(&self, start: Time, end: Time) -> Result<Self, CameraError> {
        self.remapped(Edit::Cut(start, end))
    }

    pub fn insert_time(&self, at: Time, length: Time) -> Result<Self, CameraError> {
        if length < Time::ZERO {
            return Err(CameraError::InvalidTime);
        }
        if length == Time::ZERO {
            return Ok(self.clone());
        }
        self.remapped(Edit::Insert(at, length))
    }

    pub fn speed_range(&self, start: Time, end: Time, length: Time) -> Result<Self, CameraError> {
        if length <= Time::ZERO {
            return Err(CameraError::InvalidTime);
        }
        self.remapped(Edit::Scale(start, end, length))
    }

    /// A bounded view of this camera, rebased to a composition asset's zero clock.
    pub fn window(&self, start: Time, end: Time) -> Result<Self, CameraError> {
        self.remapped(Edit::Window(start, end))
    }

    fn remapped(&self, edit: Edit) -> Result<Self, CameraError> {
        self.validate()?;
        let (from, to) = match edit {
            Edit::Cut(a, b) | Edit::Scale(a, b, _) | Edit::Window(a, b) => {
                if b <= a {
                    return Err(CameraError::InvalidTime);
                }
                (a, b)
            }
            Edit::Insert(at, _) => (at, at),
        };
        if from < Time::ZERO {
            return Err(CameraError::InvalidTime);
        }
        if !self.view.is_animated() {
            return Ok(self.clone());
        }
        let last = self.view.keyframes.last().expect("animated").time.max(to);
        let mut boundaries = vec![Time::ZERO, from, to, last];
        boundaries.extend(self.view.keyframes.iter().map(|k| k.time));
        boundaries.sort();
        boundaries.dedup();
        let mut pieces = Vec::new();
        for pair in boundaries.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let shift = |time: Time, delta: i128| checked(i128::from(time.ticks()) + delta);
            let output = match edit {
                Edit::Cut(start, end) => {
                    if a >= start && b <= end {
                        continue;
                    }
                    let delta = if a >= end {
                        i128::from(start.ticks()) - i128::from(end.ticks())
                    } else {
                        0
                    };
                    shift(a, delta)?..shift(b, delta)?
                }
                Edit::Insert(at, length) => {
                    let delta = if a >= at {
                        i128::from(length.ticks())
                    } else {
                        0
                    };
                    shift(a, delta)?..shift(b, delta)?
                }
                Edit::Scale(start, end, length) => {
                    let map = |time: Time| {
                        if time <= start {
                            Ok(time)
                        } else if time >= end {
                            shift(
                                time,
                                i128::from(length.ticks()) - i128::from((end - start).ticks()),
                            )
                        } else {
                            let n = i128::from((time - start).ticks()) * i128::from(length.ticks());
                            let d = i128::from((end - start).ticks());
                            checked(i128::from(start.ticks()) + (n + d / 2) / d)
                        }
                    };
                    map(a)?..map(b)?
                }
                Edit::Window(start, end) => {
                    if a < start || b > end {
                        continue;
                    }
                    a - start..b - start
                }
            };
            if output.start < output.end {
                pieces.push(Piece {
                    source: a..b,
                    output,
                    easing: self.piece_easing(a, b),
                    clock: None,
                });
            }
        }
        if let Edit::Insert(at, length) = edit {
            pieces.push(Piece {
                source: at..at,
                output: at..checked(i128::from(at.ticks()) + i128::from(length.ticks()))?,
                easing: Some(Easing::Hold),
                clock: None,
            });
        }
        if let Edit::Scale(start, end, length) = edit {
            pieces = self.scaled_pieces(ScaleClock { start, end, length }, last)?;
        }
        pieces.sort_by_key(|p| p.output.start);
        let (final_source, final_output) = match edit {
            Edit::Cut(start, end) => (last, last - (end - start)),
            Edit::Insert(_, length) => (
                last,
                checked(i128::from(last.ticks()) + i128::from(length.ticks()))?,
            ),
            Edit::Scale(start, end, length) => (
                last,
                checked(
                    i128::from(last.ticks()) + i128::from(length.ticks())
                        - i128::from((end - start).ticks()),
                )?,
            ),
            Edit::Window(start, end) => (end, end - start),
        };
        let mut keys = Vec::new();
        for (index, piece) in pieces.iter().enumerate() {
            let mut end = piece.output.end;
            // A cut's right side owns the join. Keep the left side until the last
            // representable tick; do not spread its jump across the preceding ease.
            let next_value = pieces
                .get(index + 1)
                .map_or_else(|| self.at(final_source), |next| self.at(next.source.start));
            if self.at(piece.source.end) != next_value {
                end -= Time(1);
            }
            let easing = piece
                .easing
                .filter(|e| end == piece.output.end || matches!(e, Easing::Linear | Easing::Hold))
                .filter(|e| self.easing_matches(piece, piece.output.start, end, *e));
            if let Some(easing) = easing {
                push(
                    &mut keys,
                    piece.output.start,
                    self.sample(piece, piece.output.start),
                    easing,
                )?;
                if end > piece.output.start {
                    push(&mut keys, end, self.sample(piece, end), Easing::Hold)?;
                }
            } else {
                self.subdivide(piece, piece.output.start, end, &mut keys)?;
            }
        }
        push(&mut keys, final_output, self.at(final_source), Easing::Hold)?;
        let mut result = self.clone();
        result.view.keyframes = keys;
        result.validate()?;
        Ok(result)
    }

    fn piece_easing(&self, from: Time, to: Time) -> Option<Easing> {
        let keys = &self.view.keyframes;
        let index = keys.partition_point(|key| key.time <= from);
        if index == 0 || index == keys.len() {
            return Some(Easing::Hold);
        }
        let (a, b) = (&keys[index - 1], &keys[index]);
        if matches!(a.easing, Easing::Linear | Easing::Hold) || (a.time == from && b.time == to) {
            Some(a.easing)
        } else {
            None
        }
    }

    fn sample(&self, piece: &Piece, at: Time) -> CameraView {
        if let Some(clock) = piece.clock {
            return self.at(clock.source(at));
        }
        if at == piece.output.start {
            return self.at(piece.source.start);
        }
        if at == piece.output.end {
            return self.at(piece.source.end);
        }
        let n = i128::from((at - piece.output.start).ticks())
            * i128::from((piece.source.end - piece.source.start).ticks());
        let d = i128::from((piece.output.end - piece.output.start).ticks());
        let source = piece.source.start + Time(((n + d / 2) / d) as i64);
        self.at(source)
    }

    fn scaled_pieces(&self, clock: ScaleClock, last: Time) -> Result<Vec<Piece>, CameraError> {
        let finish = clock.first_output_at(last)?;
        let mut boundaries = vec![
            Time::ZERO,
            clock.start,
            checked(i128::from(clock.start.ticks()) + i128::from(clock.length.ticks()))?,
            finish,
        ];
        for (index, key) in self.view.keyframes.iter().enumerate() {
            let at = clock.first_output_at(key.time)?;
            boundaries.push(at);
            // A held value changes at the first output tick whose global source
            // reaches the key. Its predecessor must remain on the previous side.
            if key.time > clock.start
                && key.time < clock.end
                && at > Time::ZERO
                && index > 0
                && self.view.keyframes[index - 1].easing == Easing::Hold
                && self.view.keyframes[index - 1].value != key.value
            {
                boundaries.push(at - Time(1));
            }
        }
        boundaries.sort();
        boundaries.dedup();
        Ok(boundaries
            .windows(2)
            .filter(|p| p[0] < p[1])
            .map(|p| {
                let from = clock.source(p[0]);
                let to = clock.source(p[1]);
                Piece {
                    source: from..to,
                    output: p[0]..p[1],
                    easing: self.piece_easing(from, to),
                    clock: Some(clock),
                }
            })
            .collect())
    }

    fn easing_matches(&self, piece: &Piece, from: Time, to: Time, easing: Easing) -> bool {
        let span = (to - from).ticks();
        if span <= 1 {
            return true;
        }
        let a = self.sample(piece, from);
        let b = self.sample(piece, to);
        (1..16).all(|n| {
            let at = from + Time((i128::from(span) * n / 16) as i64);
            let progress = ((at - from).ticks() as f64 / span as f64) as f32;
            pixel_error(self.sample(piece, at), a.lerp(b, easing.apply(progress))) <= PIXEL_ERROR
        })
    }

    fn subdivide(
        &self,
        piece: &Piece,
        from: Time,
        to: Time,
        keys: &mut Vec<Keyframe<CameraView>>,
    ) -> Result<(), CameraError> {
        let mut pending = vec![(from, to, 0_u8)];
        while let Some((a, b, depth)) = pending.pop() {
            let av = self.sample(piece, a);
            let bv = self.sample(piece, b);
            let span = (b - a).ticks();
            let acceptable = span <= 1
                || (1..16).all(|n| {
                    let at = a + Time((i128::from(span) * n / 16) as i64);
                    let progress = (at - a).ticks() as f64 / span as f64;
                    pixel_error(self.sample(piece, at), av.lerp(bv, progress as f32)) <= PIXEL_ERROR
                });
            if acceptable {
                push(keys, a, av, Easing::Linear)?;
                if b > a {
                    push(keys, b, bv, Easing::Hold)?;
                }
            } else {
                if depth >= MAX_DEPTH || keys.len() + pending.len() >= MAX_KEYS {
                    return Err(CameraError::PrecisionLimit);
                }
                let middle = a + Time(span / 2);
                pending.push((middle, b, depth + 1));
                pending.push((a, middle, depth + 1));
            }
        }
        Ok(())
    }
}

fn checked(ticks: i128) -> Result<Time, CameraError> {
    i64::try_from(ticks)
        .map(Time)
        .map_err(|_| CameraError::InvalidTime)
}

fn push(
    keys: &mut Vec<Keyframe<CameraView>>,
    time: Time,
    value: CameraView,
    easing: Easing,
) -> Result<(), CameraError> {
    if let Some(last) = keys.last_mut() {
        if last.time == time {
            *last = Keyframe {
                time,
                value,
                easing,
            };
            return Ok(());
        }
        if last.time > time {
            return Err(CameraError::InvalidKeys);
        }
    }
    if keys.len() >= MAX_KEYS {
        return Err(CameraError::PrecisionLimit);
    }
    keys.push(Keyframe {
        time,
        value,
        easing,
    });
    Ok(())
}

fn pixel_error(a: CameraView, b: CameraView) -> f64 {
    let centers = a
        .center
        .into_iter()
        .zip(b.center)
        .map(|(a, b)| (f64::from(a) - f64::from(b)).abs())
        .fold(0.0, f64::max);
    (centers + (f64::from(a.extent) - f64::from(b.extent)).abs() * 0.5) * 16_384.0
        / f64::from(a.extent.min(b.extent))
}
