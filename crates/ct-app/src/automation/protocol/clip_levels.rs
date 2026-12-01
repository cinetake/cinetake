//! Independent raw saved target slots, not a measured or effective loudness.
use super::ClipPoseValue;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipAudioLevels {
    pub leveling: SavedAudioLevel,
    pub normalize: SavedAudioLevel,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum SavedAudioLevel {
    None {},
    Finite { value: ClipPoseValue },
    Invalid {},
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn levels_wire_keeps_old_omission_requires_both_raw_slots_and_checks_distinct_units() {
        let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let missing: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(missing.audio_levels, None);
        assert_eq!(serde_json::to_value(missing).unwrap(), old);
        let both = json!({"leveling":{"state":"finite","value":"-100"},"normalize":{"state":"finite","value":"-0"}});
        let raw: ClipAudioLevels = serde_json::from_value(both.clone()).unwrap();
        assert_eq!(serde_json::to_value(raw).unwrap(), both);
        for invalid in [
            json!({"leveling":{"state":"none"}}),
            json!({"normalize":{"state":"none"}}),
            json!({"leveling":{"state":"none"},"normalize":{"state":"none"},"effective":true}),
            json!({"leveling":{"state":"none","value":"0"},"normalize":{"state":"invalid"}}),
            json!({"leveling":{"state":"finite","value":"NaN"},"normalize":{"state":"none"}}),
        ] {
            assert!(serde_json::from_value::<ClipAudioLevels>(invalid).is_err());
        }
        for (tag, key, values) in [
            ("set_clip_leveling", "target_millilufs", [-36000_i64, -6000]),
            ("set_clip_normalize", "peak_millidb", [-24000, 0]),
        ] {
            for value in values {
                let mut wire = json!({"edit":tag,"clip":"18446744073709551615"});
                wire[key] = json!(value.to_string());
                let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
                assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
                assert!(request(edit).validate().is_ok());
            }
            let incomplete = json!({"edit":tag,"clip":"1"});
            assert!(serde_json::from_value::<Edit>(incomplete).is_err());
            let mut wrong = json!({"edit":tag,"clip":"1"});
            wrong[key] = json!(0);
            assert!(serde_json::from_value::<Edit>(wrong).is_err());
        }
        for edit in [
            Edit::SetClipLeveling {
                clip: U64(1),
                target_millilufs: I64(-36001),
            },
            Edit::SetClipLeveling {
                clip: U64(1),
                target_millilufs: I64(-5999),
            },
            Edit::SetClipNormalize {
                clip: U64(1),
                peak_millidb: I64(-24001),
            },
            Edit::SetClipNormalize {
                clip: U64(1),
                peak_millidb: I64(1),
            },
        ] {
            assert_eq!(
                request(edit).validate().unwrap_err().code,
                Code::InvalidEdit
            );
        }
        for wire in [
            json!({"edit":"set_clip_leveling","clip":"1","target_millilufs":"-06000"}),
            json!({"edit":"set_clip_normalize","clip":"1","peak_millidb":"-0"}),
            json!({"edit":"clear_clip_leveling","clip":"1","target_millilufs":"-6000"}),
            json!({"edit":"clear_clip_normalize","clip":"1","peak_millidb":"0"}),
        ] {
            assert!(serde_json::from_value::<Edit>(wire).is_err());
        }
        for tag in ["clear_clip_leveling", "clear_clip_normalize"] {
            assert!(
                request(serde_json::from_value(json!({"edit":tag,"clip":"1"})).unwrap())
                    .validate()
                    .is_ok()
            );
        }
        for result in [
            EditResult::SetClipLeveling { clip: U64(1) },
            EditResult::ClearClipLeveling { clip: U64(1) },
            EditResult::SetClipNormalize { clip: U64(1) },
            EditResult::ClearClipNormalize { clip: U64(1) },
        ] {
            assert_eq!(
                serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap())
                    .unwrap(),
                result
            );
        }
        for tag in [
            "set_clip_leveling",
            "clear_clip_leveling",
            "set_clip_normalize",
            "clear_clip_normalize",
        ] {
            assert!(
                Capabilities::default()
                    .batch_edits
                    .iter()
                    .any(|edit| edit == tag)
            );
        }
    }
}
