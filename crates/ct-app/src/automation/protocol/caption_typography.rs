//! Saved scalar typography only; explicit nonfinite nulls are not missing fields.
use super::ClipPoseValue;
use serde::{Deserialize, Deserializer, Serialize, de};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CaptionTypography {
    pub size: Option<ClipPoseValue>,
    pub margin: Option<ClipPoseValue>,
}

impl<'de> Deserialize<'de> for CaptionTypography {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(field_identifier, rename_all = "snake_case")]
        enum Field {
            Size,
            Margin,
        }

        struct Typography;
        impl<'de> de::Visitor<'de> for Typography {
            type Value = CaptionTypography;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("an object with required nullable size and margin")
            }

            fn visit_map<A: de::MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut size = None;
                let mut margin = None;
                while let Some(field) = map.next_key()? {
                    match field {
                        Field::Size => {
                            if size.is_some() {
                                return Err(de::Error::duplicate_field("size"));
                            }
                            size = Some(map.next_value::<Option<ClipPoseValue>>()?);
                        }
                        Field::Margin => {
                            if margin.is_some() {
                                return Err(de::Error::duplicate_field("margin"));
                            }
                            margin = Some(map.next_value::<Option<ClipPoseValue>>()?);
                        }
                    }
                }
                Ok(CaptionTypography {
                    size: size.ok_or_else(|| de::Error::missing_field("size"))?,
                    margin: margin.ok_or_else(|| de::Error::missing_field("margin"))?,
                })
            }
        }
        deserializer.deserialize_map(Typography)
    }
}
