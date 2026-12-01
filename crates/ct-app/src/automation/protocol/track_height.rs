//! Required nullable display height, separate from raw presence in old replies.
use super::U64;
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TrackHeight {
    None,
    Value(U64),
}

impl TrackHeight {
    pub const fn as_option(self) -> Option<u64> {
        match self {
            Self::None => None,
            Self::Value(U64(value)) => Some(value),
        }
    }
}

pub(super) fn required_height<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<TrackHeight, D::Error> {
    TrackHeight::deserialize(deserializer)
}

pub(super) fn present_height<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<TrackHeight>, D::Error> {
    required_height(deserializer).map(Some)
}

pub(in crate::automation) fn valid_track_height(height: TrackHeight) -> bool {
    match height {
        TrackHeight::None => true,
        TrackHeight::Value(U64(value)) => (u64::from(ct_model::Track::DEFAULT_HEIGHT)
            ..=u64::from(ct_model::Track::MAX_HEIGHT))
            .contains(&value),
    }
}

#[cfg(test)]
mod tests {
    use crate::automation::protocol::*;
    use serde_json::json;

    fn request(edit: Edit) -> Request {
        Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![edit],
            },
        }
    }

    #[test]
    fn track_height_requires_explicit_nullable_canonical_input_and_preserves_raw_read_presence() {
        for (wire_height, height) in [
            (json!(null), TrackHeight::None),
            (json!("58"), TrackHeight::Value(U64(58))),
            (json!("240"), TrackHeight::Value(U64(240))),
        ] {
            let wire = json!({"edit":"set_track_height","track":"18446744073709551615","height":wire_height});
            let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
            assert!(request(edit).validate().is_ok());
            assert_eq!(serde_json::to_value(height).unwrap(), wire_height);
            assert_eq!(
                height.as_option(),
                match height {
                    TrackHeight::None => None,
                    TrackHeight::Value(value) => Some(value.0),
                }
            );
        }
        for value in [0, 57, 241, u64::MAX] {
            let edit = Edit::SetTrackHeight {
                track: U64(1),
                height: TrackHeight::Value(U64(value)),
            };
            assert_eq!(
                request(edit).validate().unwrap_err().code,
                Code::InvalidEdit
            );
        }
        assert_eq!(
            request(Edit::SetTrackHeight {
                track: U64(0),
                height: TrackHeight::None
            })
            .validate()
            .unwrap_err()
            .code,
            Code::InvalidRequest
        );
        let wire = json!({"edit":"set_track_height","track":"1","height":null});
        for field in ["track", "height"] {
            let mut missing = wire.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Edit>(missing).is_err());
        }
        for (field, value) in [
            ("track", json!(1)),
            ("track", json!("01")),
            ("height", json!(58)),
            ("height", json!(58.0)),
            ("height", json!(false)),
            ("height", json!("058")),
            ("height", json!("+58")),
            ("height", json!("-1")),
            ("height", json!({"value":"58"})),
            ("height", json!([])),
            ("pixels", json!("58")),
        ] {
            let mut bad = wire.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        let legacy = json!({"id":"1","track_index":"0","name":null,"name_truncated":false,"locked":false,"hidden":false,"muted":false,"clip_count":"0"});
        let old: TrackInfo = serde_json::from_value(legacy.clone()).unwrap();
        assert_eq!(old.height, None);
        assert_eq!(serde_json::to_value(old).unwrap(), legacy);
        for (height, expected) in [
            (json!(null), TrackHeight::None),
            (json!("0"), TrackHeight::Value(U64(0))),
            (json!("58"), TrackHeight::Value(U64(58))),
            (json!("240"), TrackHeight::Value(U64(240))),
            (json!("65535"), TrackHeight::Value(U64(65535))),
        ] {
            let mut raw = legacy.clone();
            raw["height"] = height;
            let row: TrackInfo = serde_json::from_value(raw.clone()).unwrap();
            assert_eq!(row.height, Some(expected));
            assert_eq!(
                serde_json::to_value(row).unwrap(),
                raw,
                "raw u16 metadata must not clamp or canonicalize58 to null"
            );
        }
        let result = EditResult::SetTrackHeight { track: U64(1) };
        assert_eq!(
            serde_json::to_value(&result).unwrap(),
            json!({"edit":"set_track_height","track":"1"})
        );
        assert_eq!(
            serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
            result
        );
        assert!(
            Capabilities::default()
                .batch_edits
                .iter()
                .any(|tag| tag == "set_track_height")
        );
    }
}
