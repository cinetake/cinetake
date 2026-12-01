//! Raw compressor metadata; finite legacy values do not imply setter admission.
use super::ClipPoseValue;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipAudioCompressor {
    None {},
    Finite {
        threshold_db: ClipPoseValue,
        ratio: ClipPoseValue,
        attack_ms: ClipPoseValue,
        release_ms: ClipPoseValue,
        makeup_db: ClipPoseValue,
        knee_db: ClipPoseValue,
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
    fn compressor_wire_requires_whole_config_and_keeps_old_reply_and_other_domains_exact() {
        let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let missing: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(missing.audio_compressor, None);
        assert_eq!(serde_json::to_value(missing).unwrap(), old);
        let finite = json!({"state":"finite","threshold_db":"-0","ratio":"-1","attack_ms":"0","release_ms":"5000","makeup_db":"-1","knee_db":"100"});
        for wire in [
            json!({"state":"none"}),
            finite.clone(),
            json!({"state":"invalid"}),
        ] {
            let typed: ClipAudioCompressor = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(typed).unwrap(), wire);
        }
        for field in [
            "threshold_db",
            "ratio",
            "attack_ms",
            "release_ms",
            "makeup_db",
            "knee_db",
        ] {
            let mut missing = finite.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<ClipAudioCompressor>(missing).is_err());
        }
        for bad in [
            json!({"state":"none","ratio":"1"}),
            json!({"state":"invalid","ratio":"1"}),
        ] {
            assert!(serde_json::from_value::<ClipAudioCompressor>(bad).is_err());
        }
        let wire = json!({"edit":"set_clip_compressor","clip":"18446744073709551615","threshold_millidb":"-60000","ratio_milli":"1000","attack_micros":"100","release_ms":"10","makeup_millidb":"0","knee_millidb":"0"});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
        assert!(request(edit).validate().is_ok());
        let mut upper = wire.clone();
        for (key, value) in [
            ("threshold_millidb", "0"),
            ("ratio_milli", "20000"),
            ("attack_micros", "200000"),
            ("release_ms", "2000"),
            ("makeup_millidb", "24000"),
            ("knee_millidb", "24000"),
        ] {
            upper[key] = json!(value);
        }
        assert!(
            request(serde_json::from_value(upper).unwrap())
                .validate()
                .is_ok()
        );
        for field in [
            "clip",
            "threshold_millidb",
            "ratio_milli",
            "attack_micros",
            "release_ms",
            "makeup_millidb",
            "knee_millidb",
        ] {
            let mut missing = wire.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Edit>(missing).is_err());
        }
        for (field, value) in [
            ("threshold_millidb", "-60001"),
            ("threshold_millidb", "1"),
            ("ratio_milli", "999"),
            ("ratio_milli", "20001"),
            ("attack_micros", "99"),
            ("attack_micros", "200001"),
            ("release_ms", "9"),
            ("release_ms", "2001"),
            ("makeup_millidb", "24001"),
            ("knee_millidb", "24001"),
        ] {
            let mut invalid = wire.clone();
            invalid[field] = json!(value);
            assert_eq!(
                request(serde_json::from_value(invalid).unwrap())
                    .validate()
                    .unwrap_err()
                    .code,
                Code::InvalidEdit
            );
        }
        for (field, value) in [
            ("ratio_milli", json!(1000)),
            ("attack_micros", json!("0100")),
            ("threshold_millidb", json!("-0")),
            ("extra", json!(true)),
        ] {
            let mut invalid = wire.clone();
            invalid[field] = value;
            assert!(serde_json::from_value::<Edit>(invalid).is_err());
        }
        assert_eq!(
            request(Edit::SetTrackDucking {
                track: U64(1),
                depth_millidb: U64(12000),
                threshold_millidb: I64(-9999),
                attack_ms: U64(5),
                release_ms: U64(50)
            })
            .validate()
            .unwrap_err()
            .code,
            Code::InvalidEdit
        );
        assert_eq!(
            request(Edit::SetClipLimiter {
                clip: U64(1),
                ceiling_millidb: I64(0),
                release_ms: U64(1001)
            })
            .validate()
            .unwrap_err()
            .code,
            Code::InvalidEdit
        );
        let clear: Edit =
            serde_json::from_value(json!({"edit":"clear_clip_compressor","clip":"1"})).unwrap();
        assert!(request(clear).validate().is_ok());
        assert!(
            serde_json::from_value::<Edit>(
                json!({"edit":"clear_clip_compressor","clip":"1","ratio_milli":"1000"})
            )
            .is_err()
        );
        for result in [
            EditResult::SetClipCompressor { clip: U64(1) },
            EditResult::ClearClipCompressor { clip: U64(1) },
        ] {
            assert_eq!(
                serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap())
                    .unwrap(),
                result
            );
        }
        for tag in ["set_clip_compressor", "clear_clip_compressor"] {
            assert!(
                Capabilities::default()
                    .batch_edits
                    .iter()
                    .any(|edit| edit == tag)
            );
        }
    }
}
