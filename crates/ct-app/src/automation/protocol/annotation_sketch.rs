//! Bounded structural summary; no raw key dump, duration guess or render validation.
use super::I64;
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum AnnotationSketch {
    None {},
    Stored {
        #[serde(deserialize_with = "required_sketch")]
        sketch: Option<AnnotationSketchCurve>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum AnnotationSketchCurve {
    Canonical { duration: I64 },
    Custom {},
}

fn required_sketch<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<AnnotationSketchCurve>, D::Error> {
    Option::<AnnotationSketchCurve>::deserialize(deserializer)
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
    fn annotation_sketch_summary_requires_nullable_slot_and_write_duration_stays_separate() {
        let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let parsed: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(parsed.annotation_sketch, None);
        assert_eq!(serde_json::to_value(parsed).unwrap(), old);
        for raw in [
            json!({"state":"none"}),
            json!({"state":"stored","sketch":null}),
            json!({"state":"stored","sketch":{"state":"custom"}}),
            json!({"state":"stored","sketch":{"state":"canonical","duration":"42336000001"}}),
        ] {
            assert_eq!(
                serde_json::to_value(
                    serde_json::from_value::<AnnotationSketch>(raw.clone()).unwrap()
                )
                .unwrap(),
                raw
            );
        }
        for bad in [
            json!({"state":"stored"}),
            json!({"state":"stored","sketch":{"state":"canonical"}}),
            json!({"state":"stored","sketch":{"state":"canonical","duration":1}}),
            json!({"state":"stored","sketch":{"state":"custom","duration":"1"}}),
            json!({"state":"none","sketch":null}),
        ] {
            assert!(serde_json::from_value::<AnnotationSketch>(bad).is_err());
        }
        assert_eq!(MIN_ANNOTATION_SKETCH_DURATION_TICKS, 35_280_000);
        assert_eq!(MAX_ANNOTATION_SKETCH_DURATION_TICKS, 42_336_000_000);
        let wire = json!({"edit":"set_annotation_sketch","clip":"1","duration":"35280000"});
        for duration in [
            MIN_ANNOTATION_SKETCH_DURATION_TICKS,
            MAX_ANNOTATION_SKETCH_DURATION_TICKS,
        ] {
            let mut good = wire.clone();
            good["duration"] = json!(duration.to_string());
            let edit: Edit = serde_json::from_value(good.clone()).unwrap();
            assert_eq!(serde_json::to_value(&edit).unwrap(), good);
            assert!(request(edit).validate().is_ok());
        }
        for duration in [0, -1, 35_279_999, 42_336_000_001, i64::MIN, i64::MAX] {
            let mut bad = wire.clone();
            bad["duration"] = json!(duration.to_string());
            assert_eq!(
                request(serde_json::from_value(bad).unwrap())
                    .validate()
                    .unwrap_err()
                    .code,
                Code::InvalidEdit
            );
        }
        for bad in [
            json!({"edit":"set_annotation_sketch","clip":"1"}),
            json!({"edit":"set_annotation_sketch","clip":"01","duration":"35280000"}),
            json!({"edit":"set_annotation_sketch","clip":"1","duration":35280000}),
            json!({"edit":"set_annotation_sketch","clip":"1","duration":"035280000"}),
            json!({"edit":"set_annotation_sketch","clip":"1","duration":"35280000","keys":[]}),
            json!({"edit":"clear_annotation_sketch","clip":"1","duration":"35280000"}),
        ] {
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        assert!(
            request(
                serde_json::from_value(json!({"edit":"clear_annotation_sketch","clip":"1"}))
                    .unwrap()
            )
            .validate()
            .is_ok()
        );
        for result in [
            EditResult::SetAnnotationSketch { clip: U64(1) },
            EditResult::ClearAnnotationSketch { clip: U64(1) },
        ] {
            assert_eq!(
                serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap())
                    .unwrap(),
                result
            );
        }
        for tag in [
            "set_annotation_sketch",
            "clear_annotation_sketch",
            "set_annotation_region",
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
