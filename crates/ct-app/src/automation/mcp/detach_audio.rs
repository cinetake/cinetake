//! Existing model detachment only; callers cannot choose bindings or placement.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let mut clip = super::unsigned_schema();
    clip["not"] = json!({"const":"0"});
    edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions")
        .push(json!({
            "if":{"properties":{"edit":{"const":"detach_audio"}},"required":["edit"]},
            "then":{"required":["edit","clip"],"properties":{
                "edit":{"const":"detach_audio"},"clip":clip
            },"additionalProperties":false}
        }));
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} detach_audio is an edit_batch operation with one positive canonical saved clip ID. The initial root-only profile requires ordinary moving Media with existing valid GLOBAL video/audio bindings, unique saved library metadata, no recording link/sync group, bounded unlocked explicit-link closure and one already-existing free unlocked nonmagnetic destination chosen by the ordinary model. It neither creates a track nor chooses/falls back to another source stream. The result contains source clip, new audio clip and saved destination track IDs. Normal trim/speed/audio processing are retained; only ordinary detachment changes the source's audio binding and creates its normal sound copy. Fresh detachment after audio is gone refuses; an exact retry returns the original IDs without reinserting. Existing owner/reference/Busy/live/pending/human-draft, locks, atomic rollback and one Undo apply. No path, source acquisition, playback, device, clipboard or settings permission is added."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::protocol::{API_VERSION, Capabilities, Command, Edit, Request, U64};

    #[test]
    fn detach_audio_wire_is_closed_canonical_and_positive() {
        let value = json!({"edit":"detach_audio","clip":"18446744073709551615"});
        let edit: Edit = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(&edit).unwrap(), value);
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
        for bad in [
            json!({"edit":"detach_audio"}),
            json!({"edit":"detach_audio","clip":1}),
            json!({"edit":"detach_audio","clip":"01"}),
            json!({"edit":"detach_audio","clip":null}),
            json!({"edit":"detach_audio","clip":"1","audio_stream":"2"}),
        ] {
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        assert!(
            Request {
                version: API_VERSION,
                sequence: U64(1),
                document: None,
                command: Command::EditBatch {
                    operations: vec![Edit::DetachAudio { clip: U64(0) }]
                }
            }
            .validate()
            .is_err()
        );
        assert!(
            Capabilities::default()
                .batch_edits
                .contains(&"detach_audio".to_owned())
        );
        let mut schema = json!({"allOf":[]});
        extend(&mut schema);
        let closed = &schema["allOf"][0]["then"];
        assert_eq!(closed["required"], json!(["edit", "clip"]));
        assert_eq!(closed["additionalProperties"], false);
        assert_eq!(closed["properties"]["clip"]["not"], json!({"const":"0"}));
    }
}
