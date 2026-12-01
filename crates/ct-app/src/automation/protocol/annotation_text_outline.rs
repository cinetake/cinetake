//! Raw nullable text-outline stroke; independent from setter validation.
use super::ClipPoseValue;
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum AnnotationTextOutline {
    None {},
    Stored {
        #[serde(deserialize_with = "required_nullable")]
        outline: Option<RawAnnotationTextOutline>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawAnnotationTextOutline {
    pub color: [u8; 4],
    #[serde(deserialize_with = "required_nullable")]
    pub width: Option<ClipPoseValue>,
    pub dashed: bool,
}

fn required_nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    Option::<T>::deserialize(deserializer)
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
    fn annotation_text_outline_wire_requires_nullable_read_members_and_strict_rgba_width() {
        let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let parsed: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(parsed.annotation_text_outline, None);
        assert_eq!(serde_json::to_value(parsed).unwrap(), old);
        let raw =
            json!({"state":"stored","outline":{"color":[1,2,3,0],"width":null,"dashed":true}});
        for value in [
            json!({"state":"none"}),
            json!({"state":"stored","outline":null}),
            raw.clone(),
            json!({"state":"stored","outline":{"color":[1,2,3,255],"width":"-0","dashed":false}}),
        ] {
            assert_eq!(
                serde_json::to_value(
                    serde_json::from_value::<AnnotationTextOutline>(value.clone()).unwrap()
                )
                .unwrap(),
                value
            );
        }
        assert!(
            serde_json::from_value::<AnnotationTextOutline>(json!({"state":"stored"})).is_err()
        );
        for field in ["color", "width", "dashed"] {
            let mut missing = raw.clone();
            missing["outline"].as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<AnnotationTextOutline>(missing).is_err());
        }
        let wire = json!({"edit":"set_annotation_text_outline","clip":"1","color":[1,2,3,0],"width_millipixels":"500"});
        for width in [500, 100000] {
            let mut good = wire.clone();
            good["width_millipixels"] = json!(width.to_string());
            let edit: Edit = serde_json::from_value(good.clone()).unwrap();
            assert_eq!(serde_json::to_value(&edit).unwrap(), good);
            assert!(request(edit).validate().is_ok());
        }
        for width in [0, 499, 100001, u64::MAX] {
            let mut bad = wire.clone();
            bad["width_millipixels"] = json!(width.to_string());
            assert_eq!(
                request(serde_json::from_value(bad).unwrap())
                    .validate()
                    .unwrap_err()
                    .code,
                Code::InvalidEdit
            );
        }
        for field in ["clip", "color", "width_millipixels"] {
            let mut missing = wire.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Edit>(missing).is_err());
        }
        for (field, value) in [
            ("color", json!([1, 2, 3])),
            ("color", json!([1, 2, 3, 256])),
            ("width_millipixels", json!(500)),
            ("width_millipixels", json!("0500")),
            ("clip", json!("01")),
            ("dashed", json!(false)),
        ] {
            let mut bad = wire.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        assert!(
            request(
                serde_json::from_value(json!({"edit":"clear_annotation_text_outline","clip":"1"}))
                    .unwrap()
            )
            .validate()
            .is_ok()
        );
        assert!(
            serde_json::from_value::<Edit>(
                json!({"edit":"clear_annotation_text_outline","clip":"1","width_millipixels":"500"})
            )
            .is_err()
        );
        for result in [
            EditResult::SetAnnotationTextOutline { clip: U64(1) },
            EditResult::ClearAnnotationTextOutline { clip: U64(1) },
        ] {
            assert_eq!(
                serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap())
                    .unwrap(),
                result
            );
        }
        for tag in [
            "set_annotation_text_outline",
            "clear_annotation_text_outline",
            "set_annotation_stroke",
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
