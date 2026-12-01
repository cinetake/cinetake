//! Exact discrete-clock operations for the caption-only linear/held curve.

use crate::Time;
use crate::animation::{Easing, Keyframe};
use crate::captions::{Caption, CaptionFade};

pub(super) fn bounded(ticks: i128) -> Time {
    Time(ticks.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
}

fn relative(time: Time, origin: Time) -> Time {
    bounded(i128::from(time.ticks()) - i128::from(origin.ticks()))
}

pub(super) fn mapped(
    cue: &Caption,
    new_start: Time,
    map: impl Fn(Time) -> Time,
    breaks: &[Time],
) -> Option<CaptionFade> {
    mapped_curve(cue.fade.as_ref(), cue.start, new_start, map, breaks)
}

/// Shared linear/held retiming for opacity and visual reveal progress.
pub(super) fn mapped_curve(
    original: Option<&CaptionFade>,
    old_start: Time,
    new_start: Time,
    map: impl Fn(Time) -> Time,
    breaks: &[Time],
) -> Option<CaptionFade> {
    original.map(|original| {
        let mut fade = original.clone();
        for &at in breaks {
            fade.split_at(relative(at, old_start));
        }
        let map_local = |local: Time| {
            let absolute = bounded(i128::from(old_start.ticks()) + i128::from(local.ticks()));
            relative(map(absolute), new_start)
        };
        let guards: Vec<_> = fade
            .opacity
            .keyframes
            .windows(2)
            .filter_map(|pair| {
                let [left, right] = pair else { unreachable!() };
                let target = map_local(right.time);
                if left.easing != Easing::Hold
                    || left.value == right.value
                    || map_local(left.time) != target
                    || target.ticks() == i64::MIN
                {
                    return None;
                }
                let before = Time(target.ticks() - 1);
                source_before(
                    fade.opacity.keyframes[0].time,
                    right.time,
                    before,
                    &map_local,
                )
                .map(|source| (before, fade.opacity_at(source)))
            })
            .collect();
        fade.map_times(map_local);
        for (at, value) in guards {
            fade.split_at(at);
            let key = fade
                .opacity
                .keyframes
                .iter_mut()
                .find(|key| key.time == at)
                .expect("boundary sample");
            key.value = value;
            key.easing = Easing::Hold;
        }
        fade
    })
}

pub(super) fn insert(fade: &mut CaptionFade, at: Time, length: Time, max_local: Time) {
    if length <= Time::ZERO {
        return;
    }
    fade.split_at(at);
    let value = fade.opacity_at(at);
    fade.map_times(|time| {
        if time >= at {
            bounded(i128::from(time.ticks()) + i128::from(length.ticks())).min(max_local)
        } else {
            time
        }
    });
    let index = fade.opacity.keyframes.partition_point(|key| key.time < at);
    fade.opacity.keyframes.insert(
        index,
        Keyframe {
            time: at,
            value,
            easing: Easing::Hold,
        },
    );
}

pub(super) fn remove(fade: &mut CaptionFade, from: Time, to: Time) {
    if from >= to {
        return;
    }
    // No integer time lies between this held sample and the new right-hand phase.
    let before = bounded(i128::from(from.ticks()) - 1);
    fade.split_at(before);
    fade.split_at(to);
    fade.opacity
        .keyframes
        .retain(|key| key.time < from || key.time >= to);
    if let Some(key) = fade
        .opacity
        .keyframes
        .iter_mut()
        .find(|key| key.time == before)
    {
        key.easing = Easing::Hold;
    }
    let length = i128::from(to.ticks()) - i128::from(from.ticks());
    fade.map_times(|time| {
        if time >= to {
            bounded(i128::from(time.ticks()) - length)
        } else {
            time
        }
    });
}

pub(super) fn join(fade: &mut CaptionFade, mut tail: CaptionFade, at: Time) {
    tail.shift(at);
    let before = Time(at.ticks() - 1);
    fade.split_at(before);
    tail.split_at(at);
    fade.opacity.keyframes.retain(|key| key.time < at);
    fade.opacity
        .keyframes
        .last_mut()
        .expect("boundary sample")
        .easing = Easing::Hold;
    fade.opacity.keyframes.extend(
        tail.opacity
            .keyframes
            .into_iter()
            .filter(|key| key.time >= at),
    );
}

/// Integer retiming may collapse the one-tick guard and the jump onto one target
/// tick. Recover the last source tick represented before that jump. This bounded
/// monotone search takes at most 64 steps per collapsed edge, not per audio/frame
/// sample. The right boundary retains the usual later-key-wins rounding policy.
fn source_before(
    first: Time,
    boundary: Time,
    target: Time,
    map: &impl Fn(Time) -> Time,
) -> Option<Time> {
    let mut low = i128::from(first.ticks());
    let mut high = i128::from(boundary.ticks()) - 1;
    if high < low {
        return None;
    }
    // Earlier than the first key the curve is constant. Never probe arbitrary
    // coordinates outside the retained source domain just to recover that value.
    if map(first) > target {
        return Some(first);
    }
    while low < high {
        let middle = (low + high + 1).div_euclid(2);
        if map(Time(middle as i64)) <= target {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    Some(Time(low as i64))
}
