//! Raw saved freeze region; no source decoding, frame availability or validity claim.
use super::{ClipMaskShape, ClipPoseValue, I64};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipFreezeRegion {
    None {},
    Finite {
        shape: ClipMaskShape,
        rect: [ClipPoseValue; 4],
        radius: ClipPoseValue,
        feather: ClipPoseValue,
        frame: I64,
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
    fn freeze_region_wire_is_complete_bounded_and_raw_readback_keeps_legacy_frames() {
        let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let parsed: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(parsed.freeze_region, None);
        assert_eq!(serde_json::to_value(parsed).unwrap(), old);
        let raw = json!({"state":"finite","shape":"ellipse","rect":["-0","2","-1","0"],"radius":"-1","feather":"9","frame":i64::MIN.to_string()});
        for value in [
            json!({"state":"none"}),
            raw.clone(),
            json!({"state":"invalid"}),
        ] {
            let parsed: ClipFreezeRegion = serde_json::from_value(value.clone()).unwrap();
            assert_eq!(serde_json::to_value(parsed).unwrap(), value);
        }
        for field in ["shape", "rect", "radius", "feather", "frame"] {
            let mut missing = raw.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<ClipFreezeRegion>(missing).is_err());
        }
        for (field, value) in [
            ("rect", json!(["0", "0", "1"])),
            ("rect", json!(["0", "0", "1", "1", "0"])),
            ("radius", json!("NaN")),
            ("frame", json!(0)),
            ("shape", json!({"ellipse":null})),
            ("path", json!("unused")),
        ] {
            let mut bad = raw.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<ClipFreezeRegion>(bad).is_err());
        }
        let wire = json!({"edit":"set_clip_freeze_region","clip":"1","shape":"rectangle","left_ppm":"990000","top_ppm":"0","width_ppm":"10000","height_ppm":"1000000","radius_millipixels":"400000","feather_millipixels":"200000","frame":"0"});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
        assert!(request(edit).validate().is_ok());
        let mut max_frame = wire.clone();
        max_frame["frame"] = json!(i64::MAX.to_string());
        // Wire admission does not replace the core's saved-source extent check.
        assert!(
            request(serde_json::from_value(max_frame).unwrap())
                .validate()
                .is_ok()
        );
        for (field, value) in [
            ("left_ppm", "990001"),
            ("top_ppm", "1"),
            ("width_ppm", "9999"),
            ("width_ppm", "10001"),
            ("height_ppm", "1000001"),
            ("width_ppm", "18446744073709551615"),
            ("radius_millipixels", "400001"),
            ("feather_millipixels", "200001"),
            ("frame", "-1"),
        ] {
            let mut bad = wire.clone();
            bad[field] = json!(value);
            assert_eq!(
                request(serde_json::from_value(bad).unwrap())
                    .validate()
                    .unwrap_err()
                    .code,
                Code::InvalidEdit
            );
        }
        for field in wire
            .as_object()
            .unwrap()
            .keys()
            .filter(|field| field.as_str() != "edit")
        {
            let mut missing = wire.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Edit>(missing).is_err());
        }
        for (field, value) in [
            ("left_ppm", json!("-1")),
            ("top_ppm", json!(0)),
            ("width_ppm", json!("010000")),
            ("frame", json!("-0")),
            ("frame", json!("9223372036854775808")),
            ("shape", json!("Ellipse")),
            ("invert", json!(false)),
        ] {
            let mut bad = wire.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        let clear: Edit =
            serde_json::from_value(json!({"edit":"clear_clip_freeze_region","clip":"1"})).unwrap();
        assert!(request(clear).validate().is_ok());
        assert!(
            serde_json::from_value::<Edit>(
                json!({"edit":"clear_clip_freeze_region","clip":"1","frame":"0"})
            )
            .is_err()
        );
        for result in [
            EditResult::SetClipFreezeRegion { clip: U64(1) },
            EditResult::ClearClipFreezeRegion { clip: U64(1) },
        ] {
            assert_eq!(
                serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap())
                    .unwrap(),
                result
            );
        }
        for tag in [
            "set_clip_freeze_region",
            "clear_clip_freeze_region",
            "set_clip_mask",
            "set_clip_crop",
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
