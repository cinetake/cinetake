//! Exact saved-clip edge edit; model/source admission stays in the shared Actor.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let edge = json!({"type":"string","enum":["start","end"]});
    let time = json!({
        "type":"string","pattern":"^(0|[1-9][0-9]*)$","maxLength":19,
        "description":"Exact desired edge in current focused timeline ticks, canonical nonnegative signed-i64 string0..9223372036854775807. The typed service checks the integer bound; no floats, frame aliases, offset/duration interpretation or clamping."
    });
    edit["properties"]["edge"] = edge.clone();
    // Leave the established global time property and every older condition intact.
    edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions")
        .push(json!({
            "if":{"properties":{"edit":{"const":"trim_clip"}},"required":["edit"]},
            "then":{"required":["edit","clip","edge","time"],"properties":{
                "edit":{"const":"trim_clip"},"clip":super::unsigned_schema(),"edge":edge,"time":time
            },"additionalProperties":false}
        }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} trim_clip is an edit_batch operation requiring one exact saved clip ID, edge string start or end, and an exact nonnegative canonical signed-i64 time string. Time is the desired edge in the CURRENT focused timeline, not source time, a delta, duration, frame number or inferred clock. The result identifies clip and exact accepted time. The core resolves the unique ordinary timed Media target in the current focus and expands only its bounded existing edit/sync closure. Locked or cross-kind closure members and invalid, source-clamped, nonrepresentable or inexact results refuse; requested edges are never silently clamped. Scope and closure eligibility remain core-checked. Exact admitted equality is a true no-op. Fresh owner/reference/live/pending/E22 human-draft Busy, locks, ordinary atomic rollback/one Undo, changed-only notifications, retained retry receipts and non-root fixed-point guards remain shared. No new top-level command, source probe/path, media grant, source acquisition or output/device authority is introduced."
    ));
}
