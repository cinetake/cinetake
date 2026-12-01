//! Closed required coordinate tuple; no custom path/resource input is admitted.
use serde_json::{Value, json};
fn ppm() -> Value {
    json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,5}|1000000)$","maxLength":7})
}
pub(super) fn extend(edit: &mut Value) {
    edit["properties"]["cursor_hotspot_x_ppm"] = ppm();
    edit["properties"]["cursor_hotspot_y_ppm"] = ppm();
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    edit["allOf"].as_array_mut().expect("edit conditions").push(json!({
        "if":{"properties":{"edit":{"const":"set_clip_cursor_hotspot"}},"required":["edit"]},
        "then":{"required":["edit","clip","cursor_hotspot_x_ppm","cursor_hotspot_y_ppm"],"additionalProperties":false,"properties":{
            "edit":{"const":"set_clip_cursor_hotspot"},"clip":clip,"cursor_hotspot_x_ppm":ppm(),"cursor_hotspot_y_ppm":ppm()
        }}
    }));
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} set_clip_cursor_hotspot requires ONLY positive canonical clip STRING and BOTH distinct cursor_hotspot_x_ppm/cursor_hotspot_y_ppm canonical unsigned integer STRINGs0..1000000. It updates only an EXISTING Custom replacement hotspot pair via ordinary f32(ppm)/1000000, matching UI0..1. No missing-axis default, clamp, custom creation/path/file/image/import/picker/resource input or acquisition. Original/None and built-in replacements refuse. Reuse exact built-in cursor source qualification: unique current-focus Media clip and positive unique media identity, declared valid bound GLOBAL video stream with unique audio/video indices and nonempty declared Project::cursor_path. No discovery/read/decode/probe/readiness; preserve exact custom path, all other cursor settings/path edits, source clocks/partners/audio/FX/recipe/UI/settings. Every normal owner/ref/local+ancestor lock/Busy/live/pending/keyboard/human-draft/Root-wrapper fixed-point guard precedes equality. Equal individual axes retain saved bits incl -0; explicit finite pair can replace legacy nonfinite hotspot values without validating/reading custom path. Ordinary Root publication may still refuse unrelated invalid saved data. Extend complete built-in/clear/hotspot family comparison of replacement enum/path/hotspot bits after all ordered guards: true equal/net no-ops preserve history/async custody despite unrelated NaNs. Order matters: clearing/replacing Custom before hotspot makes the batch refuse atomically. One Undo, rollback, notifications and exact retries remain. Result identifies clip only. Existing raw path-free cursor_replacement readback already exposes independently nullable canonical hotspot components; no duplicate DTO/disclosure or renderer/model/schema/dependency/device authority is added."
    ));
}
#[cfg(test)]
#[path = "cursor_hotspot/tests.rs"]
mod tests;
