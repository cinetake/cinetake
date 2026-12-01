//! Closed ordinary edit-link batches; saved recording sync remains separate.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let mut id = super::unsigned_schema();
    id["pattern"] = json!("^[1-9][0-9]*$");
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    for (tag, minimum) in [("link_clips", 2), ("unlink_clips", 1)] {
        conditions.push(json!({
            "if":{"properties":{"edit":{"const":tag}},"required":["edit"]},
            "then":{"required":["edit","clips"],"properties":{
                "edit":{"const":tag},"clips":{"type":"array","minItems":minimum,"maxItems":super::protocol::MAX_EDIT_CLIPS,"uniqueItems":true,"items":id.clone()}
            },"additionalProperties":false}
        }));
    }
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} link_clips and unlink_clips are ordinary atomic edit_batch operations requiring ONLY clips: positive canonical saved ClipId STRINGs, unique, 2..64 for link or 1..64 for unlink. All requested clips and existing explicit edit-link partners must resolve uniquely in the CURRENT focus, complete affected closure at most64 and unlocked; original local/ancestor locks and normal owner/ref/Busy/live/pending/fixed-point guards apply even on equality. Initial profile refuses affected saved recording sync_group members for both operations instead of silently re-enabling recording auto-sync. Ordinary Timeline link/unlink may change only edit_link and auto_sync_disabled in the admitted closure, plus allocator state for a new link ID; unrelated metadata, source/time/picture/audio/markers/captions are preserved. Already linked/unlinked admitted state is a true no-op; changed operation uses one ordinary atomic batch Undo. link_clips returns link and clips; unlink_clips returns clips. Returned clips are the complete affected explicit-link closure, requested-first then existing timeline order; clients do not supply relational IDs. Inspect sync_identity retains required raw sync_group unchanged and adds optional edit_link and auto_sync_disabled. New replies include both: edit_link null is absent storage, canonical unsigned ID STRING includes raw0; auto_sync_disabled is the raw bool. Missing older fields are unavailable, never inferred null/false. A present null edit_link remains distinct from an older missing member through decoding. Reads copy only those requested clip fields without partner search, source/child lookup, validation or ownership/permission inference. Exact retry retains the original receipt. No timing, implicit selection/seek, setting, device/source/file or output authority is added."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_link_schema_is_closed_and_keeps_existing_clip_list_contracts() {
        let mut edit = json!({"properties":{"clips":{"type":"array","minItems":1,"maxItems":64,"items":super::super::unsigned_schema()},"delta":super::super::signed_schema()},"allOf":[{"retained":true}]});
        let before = edit.clone();
        extend(&mut edit);
        assert_eq!(edit["properties"], before["properties"]);
        let rules = edit["allOf"].as_array().unwrap();
        assert_eq!(rules.len(), 3);
        assert_eq!(rules[0], before["allOf"][0]);
        for (index, tag, minimum) in [(1, "link_clips", 2), (2, "unlink_clips", 1)] {
            let rule = &rules[index]["then"];
            assert_eq!(rule["required"], json!(["edit", "clips"]));
            assert_eq!(rule["properties"].as_object().unwrap().len(), 2);
            assert_eq!(rule["additionalProperties"], false);
            assert_eq!(rule["properties"]["edit"]["const"], tag);
            let clips = &rule["properties"]["clips"];
            assert_eq!(clips["type"], "array");
            assert_eq!(clips["minItems"], minimum);
            assert_eq!(clips["maxItems"], 64);
            assert_eq!(clips["uniqueItems"], true);
            assert_eq!(clips["items"]["type"], "string");
            assert_eq!(clips["items"]["pattern"], "^[1-9][0-9]*$");
        }
        let mut tool = json!({"inputSchema":{"properties":{"command":{"description":"old help","properties":{"operations":{"items":edit}}}}}});
        let old_properties = tool["inputSchema"]["properties"]["command"]["properties"].clone();
        describe(&mut tool);
        let command = &tool["inputSchema"]["properties"]["command"];
        assert_eq!(command["properties"], old_properties);
        assert!(
            command["description"]
                .as_str()
                .unwrap()
                .starts_with("old help ")
        );
        let connected = super::super::tool();
        let actual =
            &connected["inputSchema"]["properties"]["command"]["properties"]["operations"]["items"];
        for tag in ["link_clips", "unlink_clips"] {
            assert!(
                actual["properties"]["edit"]["enum"]
                    .as_array()
                    .unwrap()
                    .contains(&json!(tag))
            );
            assert!(
                actual["allOf"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|rule| rule["if"]["properties"]["edit"]["const"] == tag)
            );
        }
    }
}
