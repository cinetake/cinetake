//! Bounded literal key pages; neither values nor curves imply edit admission.
use super::{ClipPoseValue, DocumentRef, I64, TransitionEasing, U64};
use serde::{Deserialize, Deserializer, Serialize, de};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimationChannel {
    Position,
    Scale,
    Rotation,
    Opacity,
    Crop,
    AudioGain,
}

impl<'de> Deserialize<'de> for AnimationChannel {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match String::deserialize(d)?.as_str() {
            "position" => Ok(Self::Position),
            "scale" => Ok(Self::Scale),
            "rotation" => Ok(Self::Rotation),
            "opacity" => Ok(Self::Opacity),
            "crop" => Ok(Self::Crop),
            "audio_gain" => Ok(Self::AudioGain),
            value => Err(de::Error::unknown_variant(
                value,
                &[
                    "position",
                    "scale",
                    "rotation",
                    "opacity",
                    "crop",
                    "audio_gain",
                ],
            )),
        }
    }
}

fn required_value<'de, D: Deserializer<'de>>(d: D) -> Result<Option<ClipPoseValue>, D::Error> {
    Option::<ClipPoseValue>::deserialize(d)
}

/// Finite components retain canonical saved f32 text; each nonfinite is null.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipKeyValue {
    Scalar {
        #[serde(deserialize_with = "required_value")]
        value: Option<ClipPoseValue>,
    },
    Position {
        value: [Option<ClipPoseValue>; 2],
    },
    Crop {
        #[serde(deserialize_with = "required_value")]
        left: Option<ClipPoseValue>,
        #[serde(deserialize_with = "required_value")]
        top: Option<ClipPoseValue>,
        #[serde(deserialize_with = "required_value")]
        right: Option<ClipPoseValue>,
        #[serde(deserialize_with = "required_value")]
        bottom: Option<ClipPoseValue>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipKeyInfo {
    /// Raw saved signed ticks relative to the containing clip start.
    pub time: I64,
    pub value: ClipKeyValue,
    pub easing: TransitionEasing,
}

fn required_offset<'de, D: Deserializer<'de>>(d: D) -> Result<Option<U64>, D::Error> {
    Option::<U64>::deserialize(d)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipKeysInspection {
    pub document: DocumentRef,
    pub clip: U64,
    pub animation_channel: AnimationChannel,
    pub key_count: U64,
    pub base_value: ClipKeyValue,
    pub keys: Vec<ClipKeyInfo>,
    #[serde(deserialize_with = "required_offset")]
    pub next_offset: Option<U64>,
}
