//! Expose only the existing non-normal-speed Keep Pitch checkbox through typed MCP.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    edit["properties"]["enabled"] = json!({
        "type":"boolean",
        "description":"Required actual JSON boolean for set_clip_keep_pitch; strings/numbers/null refuse. Only the saved clip keep_pitch flag changes, and only for an admitted audio clip at non-normal speed."
    });
    edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions")
        .push(json!({
            "if":{"properties":{"edit":{"const":"set_clip_keep_pitch"}},"required":["edit"]},
            "then":{"required":["edit","clip","enabled"],"properties":{
                "edit":{"const":"set_clip_keep_pitch"},"clip":super::unsigned_schema(),
                "enabled":{"type":"boolean"}
            },"additionalProperties":false}
        }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows include optional keep_pitch as the exact raw saved audio.keep_pitch boolean for each containing clip, including sources not eligible for editing. New rows always include it; older missing is unknown, never default true/false. It is not measured audio, source lookup, DSP state or permission. set_clip_keep_pitch is an edit_batch operation with required canonical unsigned decimal-string clip and actual JSON boolean enabled. It targets one unique CURRENT-focused unlocked source.has_audio clip at non-normal speed, matching the existing checkbox. Normal speed refuses even equality; no implicit speed or pitch edit makes a target eligible. In admitted mode equal values are true no-ops preserving history/async authority. Only audio.keep_pitch changes: volume base/keys, fades/effects, pitch, speed, source/time/streams/sync and other fields remain. Existing strong refs/owner, Busy/live/pending/locks, checked non-root Root-wrapper fixed point, atomic rollback, one Undo, exact retry and changed notifications remain authoritative. No partner expansion, new DSP, device access, path argument, source acquisition or export permission is added."
    ));
}
