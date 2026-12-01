use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

use super::{TranscriptError, lower_hex};

macro_rules! identity {
    ($name:ident) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name([u8; 16]);

        impl $name {
            pub fn from_bytes(bytes: [u8; 16]) -> Result<Self, TranscriptError> {
                if bytes == [0; 16] {
                    Err(TranscriptError::InvalidId)
                } else {
                    Ok(Self(bytes))
                }
            }

            pub fn parse(text: &str) -> Result<Self, TranscriptError> {
                if !lower_hex(text, 32) {
                    return Err(TranscriptError::InvalidId);
                }
                let value =
                    u128::from_str_radix(text, 16).map_err(|_| TranscriptError::InvalidId)?;
                Self::from_bytes(value.to_be_bytes())
            }

            pub fn as_hex(&self) -> String {
                format!("{:032x}", u128::from_be_bytes(self.0))
            }

            pub(super) fn bytes(self) -> [u8; 16] {
                self.0
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(&self.as_hex())
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                Self::parse(&String::deserialize(deserializer)?).map_err(D::Error::custom)
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(formatter, "{:032x}", u128::from_be_bytes(self.0))
            }
        }
    };
}

identity!(TranscriptId);
identity!(TranscriptSegmentId);
identity!(TranscriptWordId);
