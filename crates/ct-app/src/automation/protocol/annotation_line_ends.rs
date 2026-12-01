//! Raw saved Line ends, without stroke/path rendering or edit-admission inference.
use serde::{Deserialize, Deserializer, Serialize, de};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AnnotationLineEnd {
    None,
    Arrow,
    Dot,
}

impl<'de> Deserialize<'de> for AnnotationLineEnd {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match String::deserialize(deserializer)?.as_str() {
            "none" => Ok(Self::None),
            "arrow" => Ok(Self::Arrow),
            "dot" => Ok(Self::Dot),
            other => Err(de::Error::unknown_variant(other, &["none", "arrow", "dot"])),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum AnnotationLineEnds {
    None {},
    Stored {
        start: AnnotationLineEnd,
        end: AnnotationLineEnd,
        freehand: bool,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::protocol::*;
    use serde_json::json;

    #[test]
    fn annotation_line_ends_wire_is_explicit_and_old_timeline_ticks_are_unchanged() {
        let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let parsed: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(parsed.annotation_line_ends, None);
        assert_eq!(serde_json::to_value(parsed).unwrap(), old);
        for raw in [
            json!({"state":"none"}),
            json!({"state":"stored","start":"none","end":"dot","freehand":true}),
            json!({"state":"stored","start":"arrow","end":"none","freehand":false}),
        ] {
            assert_eq!(
                serde_json::to_value(
                    serde_json::from_value::<AnnotationLineEnds>(raw.clone()).unwrap()
                )
                .unwrap(),
                raw
            );
        }
        for raw in [
            json!({"state":"stored","start":"none","end":"dot"}),
            json!({"state":"stored","start":"none","freehand":false}),
            json!({"state":"stored","end":"dot","freehand":false}),
            json!({"state":"stored","start":"none","end":"dot","freehand":"false"}),
        ] {
            assert!(serde_json::from_value::<AnnotationLineEnds>(raw).is_err());
        }
        let wire = json!({"edit":"set_annotation_line_ends","clip":"1","start_end":"none","end_end":"arrow"});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
        assert_eq!(
            edit,
            Edit::SetAnnotationLineEnds {
                clip: U64(1),
                start: AnnotationLineEnd::None,
                end: AnnotationLineEnd::Arrow
            }
        );
        assert!(
            Request {
                version: API_VERSION,
                sequence: U64(1),
                document: None,
                command: Command::EditBatch {
                    operations: vec![edit]
                }
            }
            .validate()
            .is_ok()
        );
        for field in ["clip", "start_end", "end_end"] {
            let mut missing = wire.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Edit>(missing).is_err());
        }
        for value in [
            json!("None"),
            json!(" dot"),
            json!({"none":null}),
            json!(null),
            json!(0),
        ] {
            assert!(serde_json::from_value::<AnnotationLineEnd>(value.clone()).is_err());
            let mut bad = wire.clone();
            bad["start_end"] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        assert!(
            serde_json::from_value::<Edit>(
                json!({"edit":"set_annotation_line_ends","clip":"1","start":"none","end":"arrow"})
            )
            .is_err()
        );
        let caption: Edit = serde_json::from_value(
            json!({"edit":"update_caption_timing","caption":"1","start":"0","end":"705600000"}),
        )
        .unwrap();
        assert!(matches!(
            caption,
            Edit::UpdateCaptionTiming {
                start: I64(0),
                end: I64(705600000),
                ..
            }
        ));
        assert!(
            serde_json::from_value::<Edit>(
                json!({"edit":"update_caption_timing","caption":"1","start":"none","end":"dot"})
            )
            .is_err()
        );
        let result = EditResult::SetAnnotationLineEnds { clip: U64(1) };
        assert_eq!(
            serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
            result
        );
        for tag in [
            "set_annotation_line_ends",
            "update_caption_timing",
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
