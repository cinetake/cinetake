//! Existing duplication only; callers cannot choose a paste clock or clipboard.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions")
        .push(json!({
            "if":{"properties":{"edit":{"const":"duplicate_clips"}},"required":["edit"]},
            "then":{"required":["edit","clips"],"properties":{
                "edit":{"const":"duplicate_clips"},
                "clips":{"type":"array","minItems":1,"maxItems":64,"uniqueItems":true,"items":super::unsigned_schema()}
            },"additionalProperties":false}
        }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} duplicate_clips is an edit_batch operation requiring an explicit array of1..64 unique canonical saved clip IDs in the CURRENT focused timeline. The ordinary editor duplicates the admitted selected/expanded set at its latest end; callers cannot select a paste clock, path, clipboard or arbitrary placement. The result's created array contains new IDs in timeline order, not requested order. The core checks exact target identity, supported subset, locks, bounded partner closure and arithmetic/model bounds before ordinary atomic publication. Existing strong owner/reference/Busy/live/pending/E22 correction guards, one Undo/rollback, changed notifications, retained retry receipts and non-root wrapper fixed-point policy remain. No new top-level command, source acquisition, path/output/device permission or clipboard control is added."
    ));
}
