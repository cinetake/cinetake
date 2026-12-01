//! Saved ChromaKey metadata only; finite legacy values do not imply admission.
use super::ClipPoseValue;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipChromaKey {
    None {},
    Finite {
        color: [u8; 3],
        tolerance: ClipPoseValue,
        softness: ClipPoseValue,
        despill: ClipPoseValue,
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
    fn chroma_key_wire_requires_rgb_and_all_ppm_preserving_raw_legacy_readback() {
        let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let parsed: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(parsed.chroma_key, None);
        assert_eq!(serde_json::to_value(parsed).unwrap(), old);
        let raw = json!({"state":"finite","color":[0,177,64],"tolerance":"-0","softness":"2","despill":"-1"});
        for value in [
            json!({"state":"none"}),
            raw.clone(),
            json!({"state":"invalid"}),
        ] {
            let parsed: ClipChromaKey = serde_json::from_value(value.clone()).unwrap();
            assert_eq!(serde_json::to_value(parsed).unwrap(), value);
        }
        for field in ["color", "tolerance", "softness", "despill"] {
            let mut missing = raw.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<ClipChromaKey>(missing).is_err());
        }
        for field in ["tolerance", "softness", "despill"] {
            let mut nonfinite = raw.clone();
            nonfinite[field] = json!("NaN");
            assert!(serde_json::from_value::<ClipChromaKey>(nonfinite).is_err());
        }
        let wire = json!({"edit":"set_clip_chroma_key","clip":"18446744073709551615","color":[0,255,0],"tolerance_ppm":"0","softness_ppm":"1000000","despill_ppm":"500000"});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
        assert!(request(edit).validate().is_ok());
        for field in [
            "clip",
            "color",
            "tolerance_ppm",
            "softness_ppm",
            "despill_ppm",
        ] {
            let mut missing = wire.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Edit>(missing).is_err());
        }
        for color in [
            json!([]),
            json!([0, 255]),
            json!([0, 255, 0, 255]),
            json!([-1, 0, 0]),
            json!([0, 256, 0]),
            json!([0, 1.0, 0]),
            json!(["0", 255, 0]),
        ] {
            let mut bad = wire.clone();
            bad["color"] = color;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        for field in ["tolerance_ppm", "softness_ppm", "despill_ppm"] {
            for value in [0_u64, 1_000_000] {
                let mut allowed = wire.clone();
                allowed[field] = json!(value.to_string());
                assert!(
                    request(serde_json::from_value(allowed).unwrap())
                        .validate()
                        .is_ok()
                );
            }
            for value in [1_000_001_u64, u64::MAX] {
                let mut bad = wire.clone();
                bad[field] = json!(value.to_string());
                assert_eq!(
                    request(serde_json::from_value(bad).unwrap())
                        .validate()
                        .unwrap_err()
                        .code,
                    Code::InvalidEdit
                );
            }
            for value in [json!(0), json!("01"), json!("-0"), json!("0.5")] {
                let mut bad = wire.clone();
                bad[field] = value;
                assert!(serde_json::from_value::<Edit>(bad).is_err());
            }
        }
        let mut alias = wire.clone();
        let color = alias.as_object_mut().unwrap().remove("color").unwrap();
        alias["key_color"] = color;
        assert!(serde_json::from_value::<Edit>(alias).is_err());
        let clear: Edit =
            serde_json::from_value(json!({"edit":"clear_clip_chroma_key","clip":"1"})).unwrap();
        assert!(request(clear).validate().is_ok());
        assert!(
            serde_json::from_value::<Edit>(
                json!({"edit":"clear_clip_chroma_key","clip":"1","color":[0,255,0]})
            )
            .is_err()
        );
        for value in [
            json!({"state":"none","color":[0,0,0]}),
            json!({"state":"invalid","tolerance":"0"}),
        ] {
            assert!(serde_json::from_value::<ClipChromaKey>(value).is_err());
        }
        for result in [
            EditResult::SetClipChromaKey { clip: U64(1) },
            EditResult::ClearClipChromaKey { clip: U64(1) },
        ] {
            assert_eq!(
                serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap())
                    .unwrap(),
                result
            );
        }
        for tag in [
            "set_clip_chroma_key",
            "clear_clip_chroma_key",
            "set_clip_color_adjust",
            "set_clip_color_parameter",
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
