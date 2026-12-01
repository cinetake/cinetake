//! Raw saved annotation shadow; no layout, source or setter-eligibility inference.
use super::ClipPoseValue;
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum AnnotationShadow {
    None {},
    Stored { shadow: AnnotationShadowValue },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum AnnotationShadowValue {
    None {},
    Stored {
        color: [u8; 4],
        offset: [Option<ClipPoseValue>; 2],
        #[serde(deserialize_with = "required_blur")]
        blur: Option<ClipPoseValue>,
    },
}

fn required_blur<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<ClipPoseValue>, D::Error> {
    Option::<ClipPoseValue>::deserialize(deserializer)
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
    fn annotation_shadow_wire_bounds_and_nullable_raw_members_preserve_old_dto() {
        let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let parsed: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(parsed.annotation_shadow, None);
        assert_eq!(serde_json::to_value(parsed).unwrap(), old);
        let raw = json!({"state":"stored","shadow":{"state":"stored","color":[1,2,3,0],"offset":[null,"-0"],"blur":null}});
        for value in [
            json!({"state":"none"}),
            json!({"state":"stored","shadow":{"state":"none"}}),
            raw.clone(),
            json!({"state":"stored","shadow":{"state":"stored","color":[1,2,3,255],"offset":["9999",null],"blur":"-1"}}),
        ] {
            assert_eq!(
                serde_json::to_value(
                    serde_json::from_value::<AnnotationShadow>(value.clone()).unwrap()
                )
                .unwrap(),
                value
            );
        }
        for field in ["color", "offset", "blur"] {
            let mut missing = raw.clone();
            missing["shadow"].as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<AnnotationShadow>(missing).is_err());
        }
        for value in [
            json!({"state":"stored"}),
            json!({"state":"stored","shadow":null}),
            json!({"state":"stored","shadow":{"state":"stored","color":[1,2,3,4],"offset":[null],"blur":null}}),
        ] {
            assert!(serde_json::from_value::<AnnotationShadow>(value).is_err());
        }
        let wire = json!({"edit":"set_annotation_shadow","clip":"1","color":[1,2,3,0],"distance_millipixels":"-200000","blur_millipixels":"100000"});
        for distance in [-200000, 0, 200000] {
            let mut good = wire.clone();
            good["distance_millipixels"] = json!(distance.to_string());
            let edit: Edit = serde_json::from_value(good.clone()).unwrap();
            assert_eq!(serde_json::to_value(&edit).unwrap(), good);
            assert!(request(edit).validate().is_ok());
        }
        for (field, value) in [
            ("distance_millipixels", "-200001"),
            ("distance_millipixels", "200001"),
            ("distance_millipixels", "-9223372036854775808"),
            ("blur_millipixels", "100001"),
            ("blur_millipixels", "18446744073709551615"),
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
        assert!(valid_annotation_shadow(0, 0));
        assert!(!valid_annotation_shadow(i64::MIN, 0));
        for field in ["clip", "color", "distance_millipixels", "blur_millipixels"] {
            let mut missing = wire.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Edit>(missing).is_err());
        }
        for (field, value) in [
            ("color", json!([1, 2, 3])),
            ("color", json!([1, 2, 3, 256])),
            ("distance_millipixels", json!(-1)),
            ("distance_millipixels", json!("-0")),
            ("blur_millipixels", json!("0100")),
            ("offset_x_millipixels", json!("0")),
        ] {
            let mut bad = wire.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        assert!(
            request(
                serde_json::from_value(json!({"edit":"clear_annotation_shadow","clip":"1"}))
                    .unwrap()
            )
            .validate()
            .is_ok()
        );
        assert!(
            serde_json::from_value::<Edit>(
                json!({"edit":"clear_annotation_shadow","clip":"1","color":[1,2,3,4]})
            )
            .is_err()
        );
        for result in [
            EditResult::SetAnnotationShadow { clip: U64(1) },
            EditResult::ClearAnnotationShadow { clip: U64(1) },
        ] {
            assert_eq!(
                serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap())
                    .unwrap(),
                result
            );
        }
        for tag in [
            "set_annotation_shadow",
            "clear_annotation_shadow",
            "set_clip_shadow",
            "set_annotation_size",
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
