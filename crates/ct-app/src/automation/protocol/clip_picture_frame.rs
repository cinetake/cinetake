//! Independent raw saved corner/border slots, without geometry or render inference.
use super::ClipPoseValue;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipPictureFrame {
    pub corners: ClipCorners,
    pub border: ClipBorder,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipCorners {
    None {},
    Finite { radius: ClipPoseValue },
    Invalid {},
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipBorder {
    None {},
    Finite {
        color: [u8; 4],
        width: ClipPoseValue,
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
    fn picture_frame_requires_independent_raw_slots_and_strict_corner_border_wire_values() {
        let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let parsed: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(parsed.picture_frame, None);
        assert_eq!(serde_json::to_value(parsed).unwrap(), old);
        let raw = json!({"corners":{"state":"finite","radius":"-0"},"border":{"state":"finite","color":[1,2,3,0],"width":"-1"}});
        let parsed: ClipPictureFrame = serde_json::from_value(raw.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), raw);
        for slot in ["corners", "border"] {
            let mut missing = raw.clone();
            missing.as_object_mut().unwrap().remove(slot);
            assert!(serde_json::from_value::<ClipPictureFrame>(missing).is_err());
            let mut null = raw.clone();
            null[slot] = json!(null);
            assert!(serde_json::from_value::<ClipPictureFrame>(null).is_err());
        }
        for corner in [
            json!({"state":"none"}),
            json!({"state":"finite","radius":"999"}),
            json!({"state":"invalid"}),
        ] {
            let typed: ClipCorners = serde_json::from_value(corner.clone()).unwrap();
            assert_eq!(serde_json::to_value(typed).unwrap(), corner);
        }
        for border in [
            json!({"state":"none"}),
            json!({"state":"finite","color":[255,255,255,255],"width":"200"}),
            json!({"state":"invalid"}),
        ] {
            let typed: ClipBorder = serde_json::from_value(border.clone()).unwrap();
            assert_eq!(serde_json::to_value(typed).unwrap(), border);
        }
        for bad in [
            json!({"state":"finite"}),
            json!({"state":"finite","radius":"NaN"}),
            json!({"state":"none","radius":"0"}),
        ] {
            assert!(serde_json::from_value::<ClipCorners>(bad).is_err());
        }
        for bad in [
            json!({"state":"finite","color":[0,0,0,0]}),
            json!({"state":"finite","width":"1"}),
            json!({"state":"finite","color":[0,0,0,0],"width":"NaN"}),
            json!({"state":"invalid","width":"1"}),
        ] {
            assert!(serde_json::from_value::<ClipBorder>(bad).is_err());
        }
        for value in [0_u64, 400_000] {
            assert!(
                request(Edit::SetClipCorners {
                    clip: U64(1),
                    radius_millipixels: U64(value)
                })
                .validate()
                .is_ok()
            );
        }
        for value in [400_001_u64, u64::MAX] {
            assert_eq!(
                request(Edit::SetClipCorners {
                    clip: U64(1),
                    radius_millipixels: U64(value)
                })
                .validate()
                .unwrap_err()
                .code,
                Code::InvalidEdit
            );
        }
        for value in [0_u64, 100_000] {
            assert!(
                request(Edit::SetClipBorder {
                    clip: U64(1),
                    color: [0, 255, 0, 0],
                    width_millipixels: U64(value)
                })
                .validate()
                .is_ok()
            );
        }
        for value in [100_001_u64, u64::MAX] {
            assert_eq!(
                request(Edit::SetClipBorder {
                    clip: U64(1),
                    color: [0; 4],
                    width_millipixels: U64(value)
                })
                .validate()
                .unwrap_err()
                .code,
                Code::InvalidEdit
            );
        }
        let wire = json!({"edit":"set_clip_border","clip":"1","color":[1,2,3,0],"width_millipixels":"100000"});
        let parsed: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), wire);
        for color in [
            json!([0, 0, 0]),
            json!([0, 0, 0, 0, 0]),
            json!([0, 256, 0, 0]),
            json!([0, 1.0, 0, 0]),
            json!(["0", 0, 0, 0]),
        ] {
            let mut bad = wire.clone();
            bad["color"] = color;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        for bad in [
            json!({"edit":"set_clip_corners","clip":"1"}),
            json!({"edit":"set_clip_corners","clip":"1","radius_millipixels":0}),
            json!({"edit":"set_clip_corners","clip":"1","radius_millipixels":"00"}),
            json!({"edit":"set_clip_corners","clip":"1","radius_millipixels":"-0"}),
            json!({"edit":"set_clip_border","clip":"1","width_millipixels":"0"}),
            json!({"edit":"clear_clip_corners","clip":"1","radius_millipixels":"0"}),
            json!({"edit":"clear_clip_border","clip":"1","color":[0,0,0,0]}),
        ] {
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        for edit in [
            Edit::ClearClipCorners { clip: U64(1) },
            Edit::ClearClipBorder { clip: U64(1) },
        ] {
            assert!(request(edit).validate().is_ok());
        }
        for result in [
            EditResult::SetClipCorners { clip: U64(1) },
            EditResult::ClearClipCorners { clip: U64(1) },
            EditResult::SetClipBorder { clip: U64(1) },
            EditResult::ClearClipBorder { clip: U64(1) },
        ] {
            assert_eq!(
                serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap())
                    .unwrap(),
                result
            );
        }
        for tag in [
            "set_clip_corners",
            "clear_clip_corners",
            "set_clip_border",
            "clear_clip_border",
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
