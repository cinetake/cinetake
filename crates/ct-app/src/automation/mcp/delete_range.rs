//! One closed delete_range branch on the existing automation command tool.
use serde_json::{Value, json};
pub(super) fn extend(edit: &mut Value) {
    edit["properties"]
        .as_object_mut()
        .expect("edit properties")
        .entry("ripple")
        .or_insert_with(|| json!({"type":"boolean"}));
    let ticks = json!({"type":"string","pattern":"^(0|[1-9][0-9]*)$","maxLength":19,
        "description":"Canonical nonnegative signed-i64 ROOT timeline tick string; checked bounds are authoritative."});
    edit["allOf"].as_array_mut().expect("existing edit rules").push(json!({
        "if":{"properties":{"edit":{"const":"delete_range"}},"required":["edit"]},
        "then":{"required":["edit","start","end","ripple"],"properties":{
            "edit":{"const":"delete_range"},"start":ticks.clone(),"end":ticks,"ripple":{"type":"boolean"}
        },"additionalProperties":false}
    }));
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("existing help");
    command["description"] = json!(format!(
        "{old} delete_range is a ROOT-only edit_batch operation with required start/end canonical signed-i64 tick strings and real boolean ripple. Require0<=start<end<=root content. It reuses ordinary Timeline::delete_range with all tracks and ripple=false Delete Range or true Stitch. First profile bounds input to64 clips, refuses Group/Lottie/nonempty locked tracks and unsafe source/key clocks. Any retained outside clip/cue fragment shorter than1ms refuses before model cutting, rather than silently widening removal. Results removed/created list original IDs now absent and fresh surviving split IDs in their respective timeline order, not transient discarded split IDs or a full change set. Normal captions/markers/keys/sync/sidechain behavior, rollback/one Undo/current owner/ref/Busy/locks and exact retry remain. Empty admitted nonripple gaps may be true no-ops. No implicit selection, seek, UI range/settings/clipboard/file/source/device authority or E22 word-boundary inference is added."
    ));
}
