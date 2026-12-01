//! Raw independent shadow/glow metadata; no source, rendering or validity inference.
use super::ClipPoseValue;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipShadowGlow {
    pub shadow: ClipShadow,
    pub glow: ClipGlow,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipShadow {
    None {},
    Finite {
        color: [u8; 4],
        offset_x: ClipPoseValue,
        offset_y: ClipPoseValue,
        blur: ClipPoseValue,
    },
    Invalid {},
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipGlow {
    None {},
    Finite {
        color: [u8; 4],
        radius: ClipPoseValue,
        intensity: ClipPoseValue,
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
    fn shadow_glow_requires_whole_configs_and_preserves_raw_independent_legacy_states() {
        let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let parsed: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(parsed.shadow_glow, None);
        assert_eq!(serde_json::to_value(parsed).unwrap(), old);
        let raw = json!({"shadow":{"state":"finite","color":[1,2,3,0],"offset_x":"-0","offset_y":"999","blur":"-1"},"glow":{"state":"finite","color":[4,5,6,0],"radius":"200","intensity":"-0"}});
        let parsed: ClipShadowGlow = serde_json::from_value(raw.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), raw);
        for slot in ["shadow", "glow"] {
            let mut missing = raw.clone();
            missing.as_object_mut().unwrap().remove(slot);
            assert!(serde_json::from_value::<ClipShadowGlow>(missing).is_err());
            let mut null = raw.clone();
            null[slot] = json!(null);
            assert!(serde_json::from_value::<ClipShadowGlow>(null).is_err());
            for state in [json!({"state":"none"}), json!({"state":"invalid"})] {
                let mut value = raw.clone();
                value[slot] = state;
                assert_eq!(
                    serde_json::to_value(
                        serde_json::from_value::<ClipShadowGlow>(value.clone()).unwrap()
                    )
                    .unwrap(),
                    value
                );
            }
        }
        for (slot, fields) in [
            ("shadow", &["color", "offset_x", "offset_y", "blur"][..]),
            ("glow", &["color", "radius", "intensity"][..]),
        ] {
            for field in fields {
                let mut bad = raw.clone();
                bad[slot].as_object_mut().unwrap().remove(*field);
                assert!(serde_json::from_value::<ClipShadowGlow>(bad).is_err());
            }
        }
        let shadow = json!({"edit":"set_clip_shadow","clip":"1","color":[0,0,0,0],"offset_x_millipixels":"-400000","offset_y_millipixels":"400000","blur_millipixels":"150000"});
        let glow = json!({"edit":"set_clip_glow","clip":"1","color":[255,255,255,255],"radius_millipixels":"150000","intensity_ppm":"2000000"});
        for wire in [&shadow, &glow] {
            let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(&edit).unwrap(), *wire);
            assert!(request(edit).validate().is_ok());
            for field in wire
                .as_object()
                .unwrap()
                .keys()
                .filter(|name| name.as_str() != "edit")
            {
                let mut missing = wire.clone();
                missing.as_object_mut().unwrap().remove(field);
                assert!(serde_json::from_value::<Edit>(missing).is_err());
            }
            for color in [
                json!([0, 0, 0]),
                json!([0, 0, 0, 0, 0]),
                json!([0, 256, 0, 0]),
                json!([0, 1.0, 0, 0]),
            ] {
                let mut bad = wire.clone();
                bad["color"] = color;
                assert!(serde_json::from_value::<Edit>(bad).is_err());
            }
        }
        for (wire, field, value) in [
            (&shadow, "offset_x_millipixels", "-400001"),
            (&shadow, "offset_y_millipixels", "400001"),
            (&shadow, "offset_x_millipixels", "-9223372036854775808"),
            (&shadow, "blur_millipixels", "150001"),
            (&glow, "radius_millipixels", "150001"),
            (&glow, "intensity_ppm", "2000001"),
            (&glow, "intensity_ppm", "18446744073709551615"),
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
        assert!(
            request(Edit::SetClipShadow {
                clip: U64(1),
                color: [0; 4],
                offset_x_millipixels: I64(0),
                offset_y_millipixels: I64(0),
                blur_millipixels: U64(0)
            })
            .validate()
            .is_ok()
        );
        assert!(
            request(Edit::SetClipGlow {
                clip: U64(1),
                color: [0; 4],
                radius_millipixels: U64(0),
                intensity_ppm: U64(0)
            })
            .validate()
            .is_ok()
        );
        for (wire, field, bad_value) in [
            (&shadow, "offset_x_millipixels", json!("-0")),
            (&shadow, "blur_millipixels", json!(0)),
            (&glow, "radius_millipixels", json!("01")),
            (&glow, "intensity_ppm", json!("0.5")),
        ] {
            let mut bad = wire.clone();
            bad[field] = bad_value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        for tag in ["clear_clip_shadow", "clear_clip_glow"] {
            assert!(
                request(serde_json::from_value(json!({"edit":tag,"clip":"1"})).unwrap())
                    .validate()
                    .is_ok()
            );
            assert!(
                serde_json::from_value::<Edit>(json!({"edit":tag,"clip":"1","color":[0,0,0,0]}))
                    .is_err()
            );
        }
        for result in [
            EditResult::SetClipShadow { clip: U64(1) },
            EditResult::ClearClipShadow { clip: U64(1) },
            EditResult::SetClipGlow { clip: U64(1) },
            EditResult::ClearClipGlow { clip: U64(1) },
        ] {
            assert_eq!(
                serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap())
                    .unwrap(),
                result
            );
        }
        for tag in [
            "set_clip_shadow",
            "clear_clip_shadow",
            "set_clip_glow",
            "clear_clip_glow",
            "set_clip_corners",
            "set_clip_chroma_key",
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
