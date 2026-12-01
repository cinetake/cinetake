//! Explicit integer canvas and exact unreduced rational rate, without UI discovery.
use serde_json::{Value, json};
pub(super) fn extend(edit: &mut Value) {
    use crate::project_format::{MAX_DIMENSION, MAX_RATE_COMPONENT};
    edit["allOf"].as_array_mut().expect("edit conditions").push(json!({
        "if":{"properties":{"edit":{"const":"set_project_format"}},"required":["edit"]},
        "then":{"required":["edit","canvas","frame_rate_num","frame_rate_den"],"properties":{
            "edit":{"const":"set_project_format"},
            "canvas":{"type":"array","minItems":2,"maxItems":2,"items":{"type":"integer","minimum":2,"maximum":MAX_DIMENSION}},
            "frame_rate_num":{"type":"integer","minimum":1,"maximum":MAX_RATE_COMPONENT},
            "frame_rate_den":{"type":"integer","minimum":1,"maximum":MAX_RATE_COMPONENT}},"additionalProperties":false}
    }));
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} set_project_format requires ONLY canvas:[width,height], frame_rate_num and frame_rate_den as explicit JSON integers. It reuses existing pure FormatDraft validation/apply: each dimension2..8192, total pixels<=33554432, each rate component1..1000000 and num/den between1 and240fps inclusive. The EXACT num/den is saved, including unreduced fractions. No float, string component, default, clamp, auto reduction, preset/monitor discovery, scaling or retiming. ROOT focus and every ROOT track unlocked (including empty tracks) are required; child focus refuses without navigation. Strong owner/current ref/Busy/live/pending/human-draft guards precede equality, including an open Project Format draft. Only root project settings.canvas and settings.frame_rate change. All clips/captions/source/key times, explicit group canvases, view, background, watermark and app preferences remain. Pure format-family batches compare only complete admitted final canvas/rate fields, so equal/net-no-ops preserve history/async custody even with unrelated legacy NaN. Normal atomic rollback, one Undo, stale refs, exact retry and change notifications apply. SetProjectFormat result is a parameterless typed acknowledgment. Existing Inspect canvas/frame_rate still describe the focused editor; their meaning is unchanged. No source/file/device/window/picker/capture or watermark/grant authority is added."
    ));
}
#[cfg(test)]
#[path = "project_format/tests.rs"]
mod tests;
