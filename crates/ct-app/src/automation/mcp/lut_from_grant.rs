//! Explicit one-shot LUT approval is distinct from existing strength/removal edits.
use serde_json::{Value, json};
pub(super) fn extend(tool: &mut Value) {
    let document = tool["inputSchema"]["properties"]["document"]["anyOf"][1].clone();
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let mut id = super::unsigned_schema();
    id["not"] = json!({"const":"0"});
    command.as_object_mut().expect("command schema").entry("allOf").or_insert_with(||json!([])).as_array_mut().expect("command conditions").push(json!({"if":{"properties":{"command":{"const":"lut_from_grant"}},"required":["command"]},"then":{"required":["command","clip","grant"],"properties":{"command":{"const":"lut_from_grant"},"clip":id,"grant":id},"additionalProperties":false}}));
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} lut_from_grant requires positive canonical decimal-string clip/grant IDs and current nonnull DocumentRef. The app user must explicitly Choose LUT, review that exact one .cube file, then Approve bounded owned-worker preparation. Only after successful Join with unchanged strong editor/document/focus/file observations is optional Grants.lut published. Absence means no ready authority; older omission alone is not support evidence, consult capabilities. Grants read never substitutes for fresh admission. LUT input is local regular non-network/non-reparse, at most16MiB UTF8, using existing finite 3D cube parser edge2..65. It introduces no wire path, shell, source acquisition, sidecar, clamp, parser change or sandbox/deadline claim. Handler performs no file/metadata/read/parse I/O and accepts only that retained validated one-shot candidate. Unique CURRENT-focused supported visual clip, local/ancestor locks, owner/ref/Busy/live/pending/jobs/keyboard/project-format draft and unchanged-root-wrapper checks precede equality. Only effects.lut changes: approved canonical path, existing strength bits exactly preserved or ordinary1.0 for None. No unrelated style qualification/clamp, source/clip/recipe/partner/UI/settings changes. Same saved path is a guarded true no-op despite NaN and consumes this grant without history or review cancellation. Changed publication is one normal atomic Undo; failure leaves slot/history and grant unchanged. Exact receipt retry works after Undo without re-consuming; a new sequence cannot reuse a consumed grant. Cancellation/dismiss/stale/Disable revokes adoption while actual worker Join/Approved pins retain custody and the existing256 resource budget/lifetime, including failed preparation. UI clearly separates Preparing/Failed/Ready with Cancel. ClipLutSet returns document,clip,changed only; existing LUT strength/removal remain unchanged."
    ));
    tool["inputSchema"].as_object_mut().expect("input schema").entry("allOf").or_insert_with(||json!([])).as_array_mut().expect("input conditions").push(json!({"if":{"properties":{"command":{"properties":{"command":{"const":"lut_from_grant"}},"required":["command"]}},"required":["command"]},"then":{"required":["document"],"properties":{"document":document}}}));
}
#[cfg(test)]
#[path = "lut_from_grant/tests.rs"]
mod tests;
