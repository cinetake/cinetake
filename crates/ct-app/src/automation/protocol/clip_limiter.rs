//! Whole saved limiter metadata, independent of parameter/DSP/source admission.
use super::ClipPoseValue;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipAudioLimiter {
    None {},
    Finite {
        ceiling_db: ClipPoseValue,
        release_ms: ClipPoseValue,
    },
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
    fn limiter_wire_raw_summary_required_members_and_distinct_setter_bounds_are_strict() {
        let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let missing: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(missing.audio_limiter, None);
        assert_eq!(serde_json::to_value(missing).unwrap(), old);
        for wire in [
            json!({"state":"none"}),
            json!({"state":"finite","ceiling_db":"-0","release_ms":"-1"}),
            json!({"state":"invalid"}),
        ] {
            let typed: ClipAudioLimiter = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(typed).unwrap(), wire);
        }
        for bad in [
            json!({"state":"none","ceiling_db":"0"}),
            json!({"state":"finite","ceiling_db":"0"}),
            json!({"state":"finite","ceiling_db":"NaN","release_ms":"1"}),
            json!({"state":"finite","ceiling_db":"0.0","release_ms":"1"}),
            json!({"state":"finite","ceiling_db":"0","release_ms":1}),
            json!({"state":"invalid","release_ms":"1"}),
        ] {
            assert!(serde_json::from_value::<ClipAudioLimiter>(bad).is_err());
        }
        for (ceiling, release) in [(-24000_i64, 1_u64), (0, 1000), (-1, 49)] {
            let wire = json!({"edit":"set_clip_limiter","clip":"18446744073709551615","ceiling_millidb":ceiling.to_string(),"release_ms":release.to_string()});
            let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
            assert!(request(edit).validate().is_ok());
        }
        for (ceiling, release) in [(-24001, 1), (1, 1), (-1, 0), (-1, 1001)] {
            assert_eq!(
                request(Edit::SetClipLimiter {
                    clip: U64(1),
                    ceiling_millidb: I64(ceiling),
                    release_ms: U64(release),
                })
                .validate()
                .unwrap_err()
                .code,
                Code::InvalidEdit
            );
        }
        // Sharing a schema property must not widen the old track-ducking admission.
        assert_eq!(
            request(Edit::SetTrackDucking {
                track: U64(1),
                depth_millidb: U64(12000),
                threshold_millidb: I64(-40000),
                attack_ms: U64(5),
                release_ms: U64(49),
            })
            .validate()
            .unwrap_err()
            .code,
            Code::InvalidEdit
        );
        for malformed in [
            json!({"edit":"set_clip_limiter","clip":"1","release_ms":"1"}),
            json!({"edit":"set_clip_limiter","clip":"1","ceiling_millidb":"0"}),
            json!({"edit":"set_clip_limiter","clip":"1","ceiling_millidb":0,"release_ms":"1"}),
            json!({"edit":"set_clip_limiter","clip":"1","ceiling_millidb":"-0","release_ms":"1"}),
            json!({"edit":"set_clip_limiter","clip":"1","ceiling_millidb":"0","release_ms":"01"}),
            json!({"edit":"clear_clip_limiter","clip":"1","release_ms":"1"}),
            json!({"edit":"clear_clip_limiter"}),
        ] {
            assert!(serde_json::from_value::<Edit>(malformed).is_err());
        }
        let clear: Edit =
            serde_json::from_value(json!({"edit":"clear_clip_limiter","clip":"1"})).unwrap();
        assert!(request(clear).validate().is_ok());
        for result in [
            EditResult::SetClipLimiter { clip: U64(1) },
            EditResult::ClearClipLimiter { clip: U64(1) },
        ] {
            assert_eq!(
                serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap())
                    .unwrap(),
                result
            );
        }
        let capabilities = Capabilities::default();
        for tag in ["set_clip_limiter", "clear_clip_limiter"] {
            assert!(capabilities.batch_edits.iter().any(|edit| edit == tag));
        }
    }
}
