//! Bounded accepted authoring metadata, not learner state or export admission.
use super::{DocumentRef, I64, MAX_TRAINING_FLOAT_BYTES, U64};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrainingInspection {
    pub document: DocumentRef,
    pub pass_percent: u8,
    pub question_count: U64,
    pub hotspot_count: U64,
    pub questions: Vec<TrainingQuestionInfo>,
    pub hotspots: Vec<TrainingHotspotInfo>,
    pub next_question_offset: Option<U64>,
    pub next_hotspot_offset: Option<U64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrainingText {
    pub text: String,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrainingQuestionInfo {
    pub id: U64,
    pub index: U64,
    pub time: I64,
    pub prompt: TrainingText,
    pub choices: Vec<TrainingText>,
    pub choice_count: U64,
    pub choices_truncated: bool,
    pub correct: U64,
    pub correct_feedback: TrainingText,
    pub incorrect_feedback: TrainingText,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrainingHotspotInfo {
    pub id: U64,
    pub index: U64,
    pub label: TrainingText,
    pub start: I64,
    pub end: I64,
    pub target: I64,
    pub rect: TrainingRect,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum TrainingRect {
    Finite { value: [TrainingFloat; 4] },
    Invalid {},
}

/// Exact canonical finite f64::to_string, including -0 and legacy coordinates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrainingFloat(String);

impl TrainingFloat {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub(in crate::automation) fn from_saved(value: f64) -> Option<Self> {
        value.is_finite().then(|| Self(value.to_string()))
    }
}

impl Serialize for TrainingFloat {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for TrainingFloat {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Canonical;
        impl<'visit> de::Visitor<'visit> for Canonical {
            type Value = TrainingFloat;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a bounded canonical finite f64 string")
            }

            fn visit_str<E: de::Error>(self, text: &str) -> Result<Self::Value, E> {
                // Check borrowed input before parsing or allocating retained text.
                if text.is_empty() || text.len() > MAX_TRAINING_FLOAT_BYTES {
                    return Err(E::custom("training float string exceeds its bound"));
                }
                let value = text.parse::<f64>().map_err(E::custom)?;
                if !value.is_finite() || value.to_string() != text {
                    return Err(E::custom("expected a canonical finite f64 string"));
                }
                Ok(TrainingFloat(text.to_owned()))
            }
        }
        deserializer.deserialize_str(Canonical)
    }
}
