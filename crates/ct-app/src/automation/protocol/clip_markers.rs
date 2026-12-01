//! Raw bounded clip-source marker rows; write admission does not constrain old reads.
use super::{I64, U64};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipMarkerInfo {
    pub id: U64,
    pub source_time: I64,
    pub label: String,
    pub label_truncated: bool,
}

#[cfg(test)]
mod tests {
    use crate::automation::protocol::*;
    use serde_json::json;

    fn request(command: Command) -> Request {
        Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command,
        }
    }

    fn batch(wire: serde_json::Value) -> Request {
        request(Command::EditBatch {
            operations: vec![serde_json::from_value(wire).unwrap()],
        })
    }

    #[test]
    fn clip_marker_wire_is_explicit_bounded_and_keeps_raw_source_ticks() {
        let inspect = json!({"command":"inspect_clip_markers","clip":"18446744073709551615","offset":"18446744073709551615","limit":64});
        let command: Command = serde_json::from_value(inspect.clone()).unwrap();
        assert_eq!(serde_json::to_value(&command).unwrap(), inspect);
        assert!(request(command).validate().is_ok());
        let mut first = inspect.clone();
        first["offset"] = json!("0");
        first["limit"] = json!(1);
        assert!(
            request(serde_json::from_value(first).unwrap())
                .validate()
                .is_ok()
        );
        for (key, value) in [
            ("clip", json!("0")),
            ("limit", json!(0)),
            ("limit", json!(65)),
        ] {
            let mut invalid = inspect.clone();
            invalid[key] = value;
            assert_eq!(
                request(serde_json::from_value(invalid).unwrap())
                    .validate()
                    .unwrap_err()
                    .code,
                Code::InvalidRequest
            );
        }
        for key in ["clip", "offset", "limit"] {
            let mut missing = inspect.clone();
            missing.as_object_mut().unwrap().remove(key);
            assert!(serde_json::from_value::<Command>(missing).is_err());
        }
        for (key, value) in [
            ("clip", json!(1)),
            ("clip", json!("01")),
            ("offset", json!("-1")),
            ("limit", json!("1")),
            ("limit", json!(1.0)),
            ("source_time", json!("0")),
        ] {
            let mut malformed = inspect.clone();
            malformed[key] = value;
            assert!(serde_json::from_value::<Command>(malformed).is_err());
        }
        for tag in ["add_clip_marker", "update_clip_marker"] {
            let wire = json!({"edit":tag,"clip":"1","marker":"18446744073709551615","source_time":"9223372036854775807","label":" Literal <marker>\nÄ "});
            let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
            assert!(
                request(Command::EditBatch {
                    operations: vec![edit]
                })
                .validate()
                .is_ok()
            );
            for text in [String::new(), "é".repeat(MAX_TEXT_BYTES / 2)] {
                let mut boundary = wire.clone();
                boundary["source_time"] = json!("0");
                boundary["label"] = json!(text);
                assert!(batch(boundary).validate().is_ok());
            }
            for (key, value) in [
                ("clip", json!("0")),
                ("marker", json!("0")),
                ("source_time", json!("-1")),
            ] {
                let mut invalid = wire.clone();
                invalid[key] = value;
                assert_eq!(
                    batch(invalid).validate().unwrap_err().code,
                    Code::InvalidEdit
                );
            }
            for label in ["a\0b".to_owned(), "é".repeat(MAX_TEXT_BYTES / 2) + "x"] {
                let mut invalid = wire.clone();
                invalid["label"] = json!(label);
                assert_eq!(
                    batch(invalid).validate().unwrap_err().code,
                    Code::InvalidRequest
                );
            }
            for key in ["clip", "marker", "source_time", "label"] {
                let mut missing = wire.clone();
                missing.as_object_mut().unwrap().remove(key);
                assert!(serde_json::from_value::<Edit>(missing).is_err());
            }
            for (key, value) in [
                ("clip", json!(1)),
                ("marker", json!("+1")),
                ("source_time", json!("-0")),
                ("source_time", json!(0)),
                ("label", json!(null)),
                ("time", json!("0")),
            ] {
                let mut malformed = wire.clone();
                malformed[key] = value;
                assert!(serde_json::from_value::<Edit>(malformed).is_err());
            }
        }
        let remove = json!({"edit":"remove_clip_marker","clip":"1","marker":"2"});
        assert!(batch(remove.clone()).validate().is_ok());
        for key in ["clip", "marker"] {
            let mut zero = remove.clone();
            zero[key] = json!("0");
            assert_eq!(batch(zero).validate().unwrap_err().code, Code::InvalidEdit);
            let mut missing = remove.clone();
            missing.as_object_mut().unwrap().remove(key);
            assert!(serde_json::from_value::<Edit>(missing).is_err());
        }
        let mut extra = remove;
        extra["label"] = json!("not a remove argument");
        assert!(serde_json::from_value::<Edit>(extra).is_err());
        let row = json!({"id":"0","source_time":"-9223372036854775808","label":"raw legacy <label>","label_truncated":true});
        let saved: ClipMarkerInfo = serde_json::from_value(row.clone()).unwrap();
        assert_eq!(serde_json::to_value(&saved).unwrap(), row);
        for key in ["id", "source_time", "label", "label_truncated"] {
            let mut missing = row.clone();
            missing.as_object_mut().unwrap().remove(key);
            assert!(serde_json::from_value::<ClipMarkerInfo>(missing).is_err());
        }
        let outcome = Outcome::ClipMarkersInfo {
            document: DocumentRef {
                token: "owned".into(),
                instance: U64(1),
                epoch: U64(2),
                revision: U64(3),
                focus: vec![U64(4)],
            },
            clip: U64(5),
            marker_count: U64(1),
            markers: vec![saved],
            next_offset: None,
        };
        let wire = serde_json::to_value(&outcome).unwrap();
        assert_eq!(wire["kind"], "clip_markers_info");
        assert_eq!(wire["markers"][0], row);
        assert_eq!(wire["next_offset"], json!(null));
        assert_eq!(serde_json::from_value::<Outcome>(wire).unwrap(), outcome);
        for result in [
            EditResult::AddClipMarker {
                clip: U64(1),
                marker: U64(2),
            },
            EditResult::UpdateClipMarker {
                clip: U64(1),
                marker: U64(2),
            },
            EditResult::RemoveClipMarker {
                clip: U64(1),
                marker: U64(2),
            },
        ] {
            assert_eq!(
                serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap())
                    .unwrap(),
                result
            );
        }
        let capabilities = Capabilities::default();
        assert!(
            capabilities
                .commands
                .iter()
                .any(|name| name == "inspect_clip_markers")
        );
        for tag in [
            "add_clip_marker",
            "update_clip_marker",
            "remove_clip_marker",
            "add_marker",
            "update_marker",
            "remove_marker",
        ] {
            assert!(capabilities.batch_edits.iter().any(|name| name == tag));
        }
    }
}
