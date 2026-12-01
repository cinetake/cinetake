//! Raw annotation TextBlock appearance; no font lookup or layout inference.
use super::{CaptionAlignment, ClipPoseValue};
use serde::{Deserialize, Deserializer, Serialize, de};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AnnotationVAlign {
    Top,
    Middle,
    Bottom,
}

impl<'de> Deserialize<'de> for AnnotationVAlign {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match String::deserialize(deserializer)?.as_str() {
            "top" => Ok(Self::Top),
            "middle" => Ok(Self::Middle),
            "bottom" => Ok(Self::Bottom),
            other => Err(de::Error::unknown_variant(
                other,
                &["top", "middle", "bottom"],
            )),
        }
    }
}

// The new annotation field is string-only without changing older Caption DTOs.
pub(super) fn alignment<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<CaptionAlignment, D::Error> {
    match String::deserialize(deserializer)?.as_str() {
        "left" => Ok(CaptionAlignment::Left),
        "center" => Ok(CaptionAlignment::Center),
        "right" => Ok(CaptionAlignment::Right),
        other => Err(de::Error::unknown_variant(
            other,
            &["left", "center", "right"],
        )),
    }
}

fn required_size<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<ClipPoseValue>, D::Error> {
    Option::<ClipPoseValue>::deserialize(deserializer)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum AnnotationTextStyle {
    None {},
    Stored {
        font: String,
        font_truncated: bool,
        #[serde(deserialize_with = "required_size")]
        size: Option<ClipPoseValue>,
        color: [u8; 4],
        bold: bool,
        italic: bool,
        #[serde(deserialize_with = "alignment")]
        align: CaptionAlignment,
        valign: AnnotationVAlign,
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
    fn annotation_style_wire_requires_all_fields_and_preserves_raw_nullable_size() {
        let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let parsed: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(parsed.annotation_style, None);
        assert_eq!(serde_json::to_value(parsed).unwrap(), old);
        let stored = json!({"state":"stored","font":"literal\nfamily","font_truncated":true,"size":null,"color":[1,2,3,0],"bold":true,"italic":false,"align":"right","valign":"bottom"});
        for size in [json!(null), json!("-0"), json!("-1"), json!("9999")] {
            let mut raw = stored.clone();
            raw["size"] = size;
            assert_eq!(
                serde_json::to_value(
                    serde_json::from_value::<AnnotationTextStyle>(raw.clone()).unwrap()
                )
                .unwrap(),
                raw
            );
        }
        assert_eq!(
            serde_json::to_value(AnnotationTextStyle::None {}).unwrap(),
            json!({"state":"none"})
        );
        for field in stored
            .as_object()
            .unwrap()
            .keys()
            .filter(|field| field.as_str() != "state")
        {
            let mut missing = stored.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<AnnotationTextStyle>(missing).is_err());
        }
        let wire = json!({"edit":"set_annotation_text_style","clip":"1","font":"","size_millipixels":"6000","color":[1,2,3,0],"bold":false,"italic":true,"align":"left","valign":"top"});
        for size in [
            MIN_ANNOTATION_TEXT_SIZE_MILLIPIXELS,
            MAX_ANNOTATION_TEXT_SIZE_MILLIPIXELS,
        ] {
            let mut good = wire.clone();
            good["size_millipixels"] = json!(size.to_string());
            let edit: Edit = serde_json::from_value(good.clone()).unwrap();
            assert_eq!(serde_json::to_value(&edit).unwrap(), good);
            assert!(request(edit).validate().is_ok());
        }
        let mut font_bound = wire.clone();
        font_bound["font"] = json!("é".repeat(MAX_CAPTION_FONT_BYTES / 2));
        assert!(
            request(serde_json::from_value(font_bound).unwrap())
                .validate()
                .is_ok()
        );
        for (field, value) in [
            ("size_millipixels", json!("5999")),
            ("size_millipixels", json!("600001")),
            ("font", json!("é".repeat(MAX_CAPTION_FONT_BYTES / 2) + "x")),
            ("font", json!("family\n")),
            ("font", json!("family\u{85}")),
        ] {
            let mut bad = wire.clone();
            bad[field] = value;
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
            ("font", json!(null)),
            ("size_millipixels", json!(6000)),
            ("size_millipixels", json!("06000")),
            ("color", json!([1, 2, 3])),
            ("color", json!([1, 2, 3, 256])),
            ("bold", json!("false")),
            ("align", json!({"left":null})),
            ("valign", json!({"top":null})),
            ("valign", json!("Top")),
            ("text", json!("not part of this operation")),
        ] {
            let mut bad = wire.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        for valign in [
            AnnotationVAlign::Top,
            AnnotationVAlign::Middle,
            AnnotationVAlign::Bottom,
        ] {
            assert_eq!(
                serde_json::from_value::<AnnotationVAlign>(serde_json::to_value(valign).unwrap())
                    .unwrap(),
                valign
            );
        }
        let result = EditResult::SetAnnotationTextStyle { clip: U64(1) };
        assert_eq!(
            serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
            result
        );
        for tag in [
            "set_annotation_text_style",
            "set_caption_font",
            "set_caption_size",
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
