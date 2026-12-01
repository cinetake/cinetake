//! Bounded stored annotation text only; no draft, font or source lookup.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipAnnotationText {
    None {},
    Stored { text: String, text_truncated: bool },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::protocol::*;
    use serde_json::json;

    fn request(text: String) -> Request {
        Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![Edit::UpdateAnnotationText { clip: U64(1), text }],
            },
        }
    }

    #[test]
    fn annotation_text_wire_preserves_literals_and_uses_existing_caption_byte_nul_policy() {
        assert_eq!(MAX_TEXT_BYTES, 4096);
        assert_eq!(MAX_INSPECT_TEXT_BYTES, 1024);
        let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let parsed: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(parsed.annotation_text, None);
        assert_eq!(serde_json::to_value(parsed).unwrap(), old);
        for raw in [
            json!({"state":"none"}),
            json!({"state":"stored","text":"","text_truncated":false}),
            json!({"state":"stored","text":"<b>literal</b>\nÄ 世界","text_truncated":false}),
            json!({"state":"stored","text":"é".repeat(MAX_INSPECT_TEXT_BYTES / 2),"text_truncated":true}),
        ] {
            let parsed: ClipAnnotationText = serde_json::from_value(raw.clone()).unwrap();
            assert_eq!(serde_json::to_value(parsed).unwrap(), raw);
        }
        for raw in [
            json!({"state":"stored","text":"text"}),
            json!({"state":"stored","text_truncated":false}),
            json!({"state":"stored","text":null,"text_truncated":false}),
            json!({"state":"stored","text":"text","text_truncated":"false"}),
            json!({"state":"stored","text":"text","text_truncated":false,"font":"unused"}),
            json!({"state":"none","path":"unused"}),
        ] {
            assert!(serde_json::from_value::<ClipAnnotationText>(raw).is_err());
        }
        for text in [
            String::new(),
            "<b>literal</b>\nÄ 世界\t".into(),
            "é".repeat(MAX_TEXT_BYTES / 2),
        ] {
            let wire = json!({"edit":"update_annotation_text","clip":"1","text":text});
            let parsed: Edit = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(parsed).unwrap(), wire);
            assert!(request(text).validate().is_ok());
        }
        for text in ["é".repeat(MAX_TEXT_BYTES / 2) + "x", "before\0after".into()] {
            assert_eq!(
                request(text).validate().unwrap_err().code,
                Code::InvalidRequest
            );
        }
        for bad in [
            json!({"edit":"update_annotation_text","clip":"1"}),
            json!({"edit":"update_annotation_text","clip":"1","text":null}),
            json!({"edit":"update_annotation_text","clip":"1","text":0}),
            json!({"edit":"update_annotation_text","clip":"01","text":"x"}),
            json!({"edit":"update_annotation_text","clip":"1","text":"x","font":"unused"}),
            json!({"edit":"update_annotation_text","clip":"1","text":"x","kind":"shape"}),
        ] {
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        let result = EditResult::UpdateAnnotationText { clip: U64(1) };
        assert_eq!(
            serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
            result
        );
        for tag in [
            "update_annotation_text",
            "update_caption_text",
            "set_clip_motion_blur",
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
