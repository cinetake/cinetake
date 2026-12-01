//! Describe containing-clip raw matte metadata on the unchanged Inspect route.
use serde_json::{Value, json};

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows also include optional matte for that containing clip's exact saved effects.matte. New rows always include it; older omitted outer matte is unavailable, never inferred absent. The CLOSED object is kind:none with no other fields, kind:track requiring track and mode, or kind:media requiring media and mode. Saved IDs are canonical U64 decimal STRINGs copied literally, including0, maximum and dangling identities; they are not row indices, global ordinals or proof a reference exists. Mode is strictly alpha/alpha_inverted/luma/luma_inverted. This O(1) Copy projection does not validate or follow references, inspect children/sources/files, sample/normalize/clamp, resolve a graph or assert renderability/readiness/edit permission. Audio-only, legacy negative-clock and locked/busy/pending/live clip metadata stays literal under existing current-focus/strong-owner/ref/retry reads. History, UI/views/selection/playhead/range/previews, ownership and jobs remain unchanged. Existing summary/paging meanings, adaptive complete-row limits and reply budgets stay unchanged; no input schema, command/grant/permission or model/renderer/UI/settings policy is added."
    ));
}
