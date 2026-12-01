//! Raw saved LUT strength only; no LUT path, name or file-read authority.
use super::ClipPoseValue;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipLut {
    None {},
    Finite { strength: ClipPoseValue },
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
    fn lut_wire_bounds_strength_without_exposing_saved_resource_identity() {
        let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let parsed: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(parsed.lut, None);
        assert_eq!(serde_json::to_value(parsed).unwrap(), old);
        for raw in [
            json!({"state":"none"}),
            json!({"state":"finite","strength":"-0"}),
            json!({"state":"finite","strength":"-1"}),
            json!({"state":"finite","strength":"2"}),
            json!({"state":"invalid"}),
        ] {
            let summary: ClipLut = serde_json::from_value(raw.clone()).unwrap();
            assert_eq!(serde_json::to_value(summary).unwrap(), raw);
        }
        for raw in [
            json!({"state":"finite"}),
            json!({"state":"finite","strength":null}),
            json!({"state":"finite","strength":1}),
            json!({"state":"finite","strength":"NaN"}),
            json!({"state":"finite","strength":"1","path":"unused.cube"}),
            json!({"state":"none","name":"unused"}),
        ] {
            assert!(serde_json::from_value::<ClipLut>(raw).is_err());
        }
        let wire = json!({"edit":"set_clip_lut_strength","clip":"1","strength_ppm":"500000"});
        for strength in [0, 500_000, MAX_CLIP_LUT_STRENGTH_PPM] {
            let mut good = wire.clone();
            good["strength_ppm"] = json!(strength.to_string());
            let edit: Edit = serde_json::from_value(good.clone()).unwrap();
            assert_eq!(serde_json::to_value(&edit).unwrap(), good);
            assert!(request(edit).validate().is_ok());
        }
        for strength in [1_000_001, u64::MAX] {
            let mut bad = wire.clone();
            bad["strength_ppm"] = json!(strength.to_string());
            assert_eq!(
                request(serde_json::from_value(bad).unwrap())
                    .validate()
                    .unwrap_err()
                    .code,
                Code::InvalidEdit
            );
        }
        for field in ["clip", "strength_ppm"] {
            let mut missing = wire.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Edit>(missing).is_err());
        }
        for (field, value) in [
            ("clip", json!("01")),
            ("strength_ppm", json!(500000)),
            ("strength_ppm", json!(0.5)),
            ("strength_ppm", json!("-1")),
            ("strength_ppm", json!("+1")),
            ("strength_ppm", json!("01")),
            ("strength_ppm", json!("1e6")),
            ("strength_ppm", json!("18446744073709551616")),
            ("path", json!("unused.cube")),
        ] {
            let mut bad = wire.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        let clear: Edit =
            serde_json::from_value(json!({"edit":"clear_clip_lut","clip":"1"})).unwrap();
        assert!(request(clear).validate().is_ok());
        assert!(
            serde_json::from_value::<Edit>(
                json!({"edit":"clear_clip_lut","clip":"1","strength_ppm":"0"})
            )
            .is_err()
        );
        for result in [
            EditResult::SetClipLutStrength { clip: U64(1) },
            EditResult::ClearClipLut { clip: U64(1) },
        ] {
            assert_eq!(
                serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap())
                    .unwrap(),
                result
            );
        }
        for tag in [
            "set_clip_lut_strength",
            "clear_clip_lut",
            "set_clip_motion_blur",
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
