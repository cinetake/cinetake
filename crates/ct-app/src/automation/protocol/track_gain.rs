//! Exact stored finite f32 text; no dB derivation, rounding or model admission.
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum TrackGain {
    Finite { linear_gain: TrackLinearGain },
    Invalid {},
}

impl TrackGain {
    pub(in crate::automation) fn from_saved(value: f32) -> Self {
        if value.is_finite() {
            Self::Finite {
                linear_gain: TrackLinearGain(value.to_string()),
            }
        } else {
            Self::Invalid {}
        }
    }
}

/// Canonical f32::to_string bytes, including the distinct saved negative zero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackLinearGain(String);

impl TrackLinearGain {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Serialize for TrackLinearGain {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for TrackLinearGain {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Canonical;
        impl<'visit> de::Visitor<'visit> for Canonical {
            type Value = TrackLinearGain;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a canonical finite f32 string")
            }

            fn visit_str<E: de::Error>(self, text: &str) -> Result<Self::Value, E> {
                // Even the longest signed finite/subnormal f32 display fits this
                // bound. Check before parsing or retaining an owned string.
                if text.is_empty() || text.len() > 64 {
                    return Err(E::custom("linear gain string exceeds its bound"));
                }
                let value = text.parse::<f32>().map_err(E::custom)?;
                if !value.is_finite() || value.to_string() != text {
                    return Err(E::custom("expected a canonical finite f32 string"));
                }
                Ok(TrackLinearGain(text.to_owned()))
            }
        }
        deserializer.deserialize_str(Canonical)
    }
}

#[cfg(test)]
#[path = "track_gain/tests.rs"]
mod tests;
