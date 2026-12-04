//! Saved transform exposure, without sampling, validation or source inference.
use super::I64;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipMotionBlur {
    None {},
    Saved {
        exposure: I64,
        include_camera: bool,
        /// Absent means false; older readers never see a true value omitted.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_content: bool,
    },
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
    fn motion_blur_wire_requires_exact_ticks_and_camera_flag_but_readback_is_raw() {
        let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let parsed: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(parsed.motion_blur, None);
        assert_eq!(serde_json::to_value(parsed).unwrap(), old);
        for raw in [
            json!({"state":"none"}),
            json!({"state":"saved","exposure":"0","include_camera":false}),
            json!({"state":"saved","exposure":"-1","include_camera":true}),
            json!({"state":"saved","exposure":i64::MIN.to_string(),"include_camera":false}),
            json!({"state":"saved","exposure":i64::MAX.to_string(),"include_camera":true}),
        ] {
            let summary: ClipMotionBlur = serde_json::from_value(raw.clone()).unwrap();
            assert_eq!(serde_json::to_value(summary).unwrap(), raw);
        }
        for raw in [
            json!({"state":"saved","exposure":"0"}),
            json!({"state":"saved","include_camera":false}),
            json!({"state":"saved","exposure":0,"include_camera":false}),
            json!({"state":"saved","exposure":"0","include_camera":null}),
            json!({"state":"none","include_camera":false}),
            json!({"state":"invalid"}),
        ] {
            assert!(serde_json::from_value::<ClipMotionBlur>(raw).is_err());
        }
        assert_eq!(MAX_CLIP_MOTION_BLUR_EXPOSURE_TICKS, 705_600_000);
        let wire = json!({"edit":"set_clip_motion_blur","clip":"1","exposure":"705600000","include_camera":true});
        for ticks in [0, MAX_CLIP_MOTION_BLUR_EXPOSURE_TICKS] {
            for include_camera in [false, true] {
                let mut good = wire.clone();
                good["exposure"] = json!(ticks.to_string());
                good["include_camera"] = json!(include_camera);
                let edit: Edit = serde_json::from_value(good.clone()).unwrap();
                assert_eq!(serde_json::to_value(&edit).unwrap(), good);
                assert!(request(edit).validate().is_ok());
            }
        }
        // Optional content flag: true round-trips, false is never written back.
        let mut content = wire.clone();
        content["include_content"] = json!(true);
        let edit: Edit = serde_json::from_value(content.clone()).unwrap();
        assert_eq!(serde_json::to_value(&edit).unwrap(), content);
        content["include_content"] = json!(false);
        let edit: Edit = serde_json::from_value(content).unwrap();
        assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
        let mut bad = wire.clone();
        bad["include_content"] = json!("true");
        assert!(serde_json::from_value::<Edit>(bad).is_err());
        let saved =
            json!({"state":"saved","exposure":"0","include_camera":false,"include_content":true});
        let summary: ClipMotionBlur = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(serde_json::to_value(summary).unwrap(), saved);
        for ticks in [-1, 705_600_001, i64::MIN, i64::MAX] {
            let mut bad = wire.clone();
            bad["exposure"] = json!(ticks.to_string());
            assert_eq!(
                request(serde_json::from_value(bad).unwrap())
                    .validate()
                    .unwrap_err()
                    .code,
                Code::InvalidEdit
            );
        }
        for field in ["clip", "exposure", "include_camera"] {
            let mut missing = wire.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Edit>(missing).is_err());
        }
        for (field, value) in [
            ("exposure", json!(0)),
            ("exposure", json!("-0")),
            ("exposure", json!("+1")),
            ("exposure", json!("01")),
            ("exposure", json!("1e3")),
            ("exposure", json!("9223372036854775808")),
            ("include_camera", json!("true")),
            ("include_camera", json!(1)),
            ("extra", json!(false)),
        ] {
            let mut bad = wire.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        let clear: Edit =
            serde_json::from_value(json!({"edit":"clear_clip_motion_blur","clip":"1"})).unwrap();
        assert!(request(clear).validate().is_ok());
        assert!(
            serde_json::from_value::<Edit>(
                json!({"edit":"clear_clip_motion_blur","clip":"1","exposure":"0"}),
            )
            .is_err()
        );
        for result in [
            EditResult::SetClipMotionBlur { clip: U64(1) },
            EditResult::ClearClipMotionBlur { clip: U64(1) },
        ] {
            assert_eq!(
                serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap())
                    .unwrap(),
                result
            );
        }
        for tag in [
            "set_clip_motion_blur",
            "clear_clip_motion_blur",
            "set_clip_mask",
            "set_clip_border",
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
