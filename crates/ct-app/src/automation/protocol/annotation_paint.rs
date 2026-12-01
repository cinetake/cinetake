//! Saved annotation paint; no source/shape eligibility or rendering inference.
use super::{CaptionBackground, ClipPoseValue};
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum AnnotationPaint {
    None {},
    Stored {
        fill: CaptionBackground,
        stroke: AnnotationStroke,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum AnnotationStroke {
    None {},
    Stored {
        color: [u8; 4],
        #[serde(deserialize_with = "required_width")]
        width: Option<ClipPoseValue>,
        dashed: bool,
    },
}

fn required_width<'de, D: Deserializer<'de>>(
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
    fn annotation_paint_wire_requires_explicit_fill_complete_stroke_and_raw_nullable_width() {
        let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let parsed: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(parsed.annotation_paint, None);
        assert_eq!(serde_json::to_value(parsed).unwrap(), old);
        let raw = json!({"state":"stored","fill":[1,2,3,0],"stroke":{"state":"stored","color":[4,5,6,0],"width":null,"dashed":true}});
        for width in [json!(null), json!("-0"), json!("-1"), json!("9999")] {
            let mut saved = raw.clone();
            saved["stroke"]["width"] = width;
            assert_eq!(
                serde_json::to_value(
                    serde_json::from_value::<AnnotationPaint>(saved.clone()).unwrap()
                )
                .unwrap(),
                saved
            );
        }
        for saved in [
            json!({"state":"none"}),
            json!({"state":"stored","fill":null,"stroke":{"state":"none"}}),
        ] {
            assert_eq!(
                serde_json::to_value(
                    serde_json::from_value::<AnnotationPaint>(saved.clone()).unwrap()
                )
                .unwrap(),
                saved
            );
        }
        for field in ["fill", "stroke"] {
            let mut missing = raw.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<AnnotationPaint>(missing).is_err());
        }
        for field in ["color", "width", "dashed"] {
            let mut missing = raw.clone();
            missing["stroke"].as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<AnnotationPaint>(missing).is_err());
        }
        for fill in [json!(null), json!([1, 2, 3, 0])] {
            let wire = json!({"edit":"set_annotation_fill","clip":"1","fill":fill});
            let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
            assert!(request(edit).validate().is_ok());
        }
        let stroke = json!({"edit":"set_annotation_stroke","clip":"1","color":[1,2,3,0],"width_millipixels":"500","dashed":false});
        for width in [
            MIN_ANNOTATION_STROKE_WIDTH_MILLIPIXELS,
            MAX_ANNOTATION_STROKE_WIDTH_MILLIPIXELS,
        ] {
            let mut good = stroke.clone();
            good["width_millipixels"] = json!(width.to_string());
            let edit: Edit = serde_json::from_value(good.clone()).unwrap();
            assert_eq!(serde_json::to_value(&edit).unwrap(), good);
            assert!(request(edit).validate().is_ok());
        }
        for width in [0, 499, 100001, u64::MAX] {
            let mut bad = stroke.clone();
            bad["width_millipixels"] = json!(width.to_string());
            assert_eq!(
                request(serde_json::from_value(bad).unwrap())
                    .validate()
                    .unwrap_err()
                    .code,
                Code::InvalidEdit
            );
        }
        for field in ["clip", "color", "width_millipixels", "dashed"] {
            let mut missing = stroke.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Edit>(missing).is_err());
        }
        for bad in [
            json!({"edit":"set_annotation_fill","clip":"1"}),
            json!({"edit":"set_annotation_fill","clip":"1","fill":[1,2,3]}),
            json!({"edit":"set_annotation_fill","clip":"1","fill":[1,2,3,256]}),
            json!({"edit":"set_annotation_fill","clip":"1","fill":null,"color":[1,2,3,4]}),
        ] {
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        for (field, value) in [
            ("color", json!([1, 2, 3])),
            ("color", json!([1, 2, 3, 0.5])),
            ("width_millipixels", json!(500)),
            ("width_millipixels", json!("0500")),
            ("dashed", json!("false")),
            ("fill", json!(null)),
        ] {
            let mut bad = stroke.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        let clear: Edit =
            serde_json::from_value(json!({"edit":"clear_annotation_stroke","clip":"1"})).unwrap();
        assert!(request(clear).validate().is_ok());
        assert!(
            serde_json::from_value::<Edit>(
                json!({"edit":"clear_annotation_stroke","clip":"1","dashed":false})
            )
            .is_err()
        );
        for result in [
            EditResult::SetAnnotationFill { clip: U64(1) },
            EditResult::SetAnnotationStroke { clip: U64(1) },
            EditResult::ClearAnnotationStroke { clip: U64(1) },
        ] {
            assert_eq!(
                serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap())
                    .unwrap(),
                result
            );
        }
        for tag in [
            "set_annotation_fill",
            "set_annotation_stroke",
            "clear_annotation_stroke",
            "set_clip_border",
            "set_caption_colors",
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
