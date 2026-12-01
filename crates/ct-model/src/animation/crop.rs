//! A shared crop rectangle channel with legacy-compatible storage.
//!
//! All four edges share key times and easing. Interpolation is a convex combination
//! of valid rectangles, so opposing edges cannot cross between keys.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::{Animatable, Easing};
use crate::Time;

/// Normalized curve error; below 0.17 source pixels even at a 16384-pixel edge.
const CURVE_TOLERANCE: f64 = 0.00001;
pub const MIN_VISIBLE: f32 = 0.01;

/// Used only after an explicit user edit; viewing legacy data never normalizes it.
pub fn editable(value: [f32; 4]) -> [f32; 4] {
    let mut value = value.map(|edge| {
        if edge.is_finite() {
            edge.clamp(0.0, 0.95)
        } else {
            0.0
        }
    });
    value[2] = value[2].min(1.0 - MIN_VISIBLE - value[0]);
    value[3] = value[3].min(1.0 - MIN_VISIBLE - value[1]);
    value
}

fn valid(value: [f32; 4]) -> bool {
    value
        .into_iter()
        .all(|v| v.is_finite() && (0.0..=0.95).contains(&v))
        && value[0] + value[2] <= 1.0 - MIN_VISIBLE + f32::EPSILON
        && value[1] + value[3] <= 1.0 - MIN_VISIBLE + f32::EPSILON
}

pub(crate) fn validate(value: &Animatable<[f32; 4]>) -> Result<(), &'static str> {
    if !valid(value.value) || value.keyframes.iter().any(|key| !valid(key.value)) {
        return Err(
            "animated crop must contain finite, non-crossing edges with at least 1% visible",
        );
    }
    if value
        .keyframes
        .windows(2)
        .any(|keys| keys[0].time >= keys[1].time)
    {
        return Err("crop keyframes must have unique, increasing times");
    }
    Ok(())
}

pub fn serialize<S: Serializer>(
    value: &Animatable<[f32; 4]>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    if value.is_animated() {
        validate(value).map_err(serde::ser::Error::custom)?;
        value.serialize(serializer)
    } else {
        value.value.serialize(serializer)
    }
}

pub fn deserialize<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Animatable<[f32; 4]>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Static([f32; 4]),
        Animated(Animatable<[f32; 4]>),
    }
    match Stored::deserialize(deserializer)? {
        Stored::Static(value) => Ok(Animatable::constant(value)),
        Stored::Animated(value) => {
            validate(&value).map_err(serde::de::Error::custom)?;
            Ok(value)
        }
    }
}

pub(crate) fn split(value: &mut Animatable<[f32; 4]>, at: Time) {
    if !value.is_animated() {
        return;
    }
    value.split(at, true, true, CURVE_TOLERANCE);
}

pub(crate) fn cut_out(value: &mut Animatable<[f32; 4]>, from: Time, to: Time) {
    value.cut_out_with_tolerance(from, to, CURVE_TOLERANCE);
}

pub(crate) fn prepare_shift(value: &mut Animatable<[f32; 4]>, at: Time, delta: Time) {
    if !value.is_animated() {
        return;
    }
    if delta > Time::ZERO {
        let held = value.at(at);
        split(value, at);
        split(value, at - Time(1));
        if let Some(key) = value
            .keyframes
            .iter_mut()
            .find(|key| key.time == at - Time(1))
        {
            key.value = held;
            key.easing = Easing::Hold;
        }
    } else if delta < Time::ZERO {
        split(value, at + delta);
        split(value, at);
    }
}
