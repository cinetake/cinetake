//! Close only the explicit-selection command on the existing single MCP tool.
use serde_json::{Value, json};

pub(super) fn extend(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let clips = json!({"type":"array","minItems":0,"maxItems":super::protocol::MAX_EDIT_CLIPS,"uniqueItems":true,"items":super::unsigned_schema()});
    command["properties"]["clips"] = clips.clone();
    command.as_object_mut().expect("command schema").entry("allOf").or_insert_with(||json!([])).as_array_mut().expect("command conditions").push(json!({
        "if":{"properties":{"command":{"const":"select_clips"}},"required":["command"]},
        "then":{"required":["command","clips"],"properties":{"command":{"const":"select_clips"},"clips":clips},"additionalProperties":false}
    }));
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} select_clips takes required clips as at most 64 unique canonical unsigned saved ClipIds in supplied order; an empty array clears. Every ID must uniquely exist in the CURRENT focused timeline, never a child/global/row lookup; no group/link expansion. A fresh document reference and conservative live/busy/pending/job/keyboard/focused-scope guards apply even to equality. Ordinary local locked clips remain selectable for inspection; no model edit permission follows. Exact existing vector plus no selected caption is a true no-op; otherwise the caption selection clears and actual UI clip-transition hooks run immediately. No model/history/seek/focus-track action occurs; ordinary owned-preview teardown may restore its prior range. selection_changed returns the current document and changed boolean, without a new model revision or view token. The reference intentionally authorizes explicit replacement, not a selection compare-and-swap: view selection can change without model revision. Exact retries retain the old receipt and never replay selection; new sequences observe/replace the current state."
    ));
}
