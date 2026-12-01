//! Existing per-track ripple deletion, distinct from ordinary DeleteClips or DeleteRange.
use serde_json::{Value, json};
pub(super) fn extend(edit: &mut Value) {
    let mut id = super::unsigned_schema();
    id["pattern"] = json!("^[1-9][0-9]*$");
    edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions")
        .push(json!({
            "if":{"properties":{"edit":{"const":"ripple_delete_clips"}},"required":["edit"]},
            "then":{"required":["edit","clips"],"properties":{
                "edit":{"const":"ripple_delete_clips"},
                "clips":{"type":"array","minItems":1,"maxItems":64,"uniqueItems":true,"items":id}
            },"additionalProperties":false}
        }));
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} ripple_delete_clips is a separate edit_batch operation requiring1..64 unique positive canonical saved clip IDs. Its first profile is ROOT-only with at most64 total root clips, unique current identities, valid checked saved source/curve clocks, no Group/Lottie and no nonempty locked track. Complete normal explicit-edit/saved-sync partners are included; normal Timeline::ripple_delete_clips removes them and closes each selected gap on that clip's own track. The removed array is the actual normal model order, not requested order (tracks in order, selected positions right-to-left within each track). It is not global DeleteRange/Stitch: normal captions/resolved clip-source markers follow retained clips, while lane markers and composition camera keep their normal unchanged clocks. Existing source bindings/material/library, clipboard, seek/settings and host UI range are preserved; only missing clip/caption/marker selections retire through normal cleanup. Atomic rollback/one Undo, current owner/ref/Busy/live/pending/human-draft/lock guards and exact retry apply. A retry returns its original receipt without deleting later/restored material. No source I/O, decoding, word-cut/phonetic algorithm, path/output/device grant or new schema is added; existing delete_clips remains unchanged."
    ));
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::protocol::{API_VERSION, Capabilities, Command, Edit, Request, U64};
    #[test]
    fn ripple_delete_wire_is_positive_bounded_closed_without_changing_old_schema_rules() {
        let value = json!({"edit":"ripple_delete_clips","clips":["18446744073709551615","1"]});
        let edit: Edit = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(&edit).unwrap(), value);
        for clips in [
            vec![],
            vec![U64(0)],
            vec![U64(1), U64(1)],
            (1..66).map(U64).collect(),
        ] {
            assert!(
                Request {
                    version: API_VERSION,
                    sequence: U64(1),
                    document: None,
                    command: Command::EditBatch {
                        operations: vec![Edit::RippleDeleteClips { clips }]
                    }
                }
                .validate()
                .is_err()
            );
        }
        for value in [
            json!({"edit":"ripple_delete_clips"}),
            json!({"edit":"ripple_delete_clips","clips":[1]}),
            json!({"edit":"ripple_delete_clips","clips":["01"]}),
            json!({"edit":"ripple_delete_clips","clips":["1"],"ripple":false}),
            json!({"edit":"ripple_delete_clips","clips":["1"],"path":"unapproved"}),
        ] {
            assert!(serde_json::from_value::<Edit>(value).is_err());
        }
        let mut schema = json!({"properties":{"clips":{"retained":true}},"allOf":[{"old":true}]});
        extend(&mut schema);
        assert_eq!(schema["properties"]["clips"], json!({"retained":true}));
        assert_eq!(schema["allOf"][0], json!({"old":true}));
        assert_eq!(
            schema["allOf"][1]["then"]["required"],
            json!(["edit", "clips"])
        );
        assert_eq!(schema["allOf"][1]["then"]["additionalProperties"], false);
        assert!(
            Capabilities::default()
                .batch_edits
                .contains(&"ripple_delete_clips".to_owned())
        );
        assert!(
            Capabilities::default()
                .batch_edits
                .contains(&"delete_clips".to_owned())
        );
    }
}
