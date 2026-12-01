//! Closed watermark state controls, separate from existing numeric anchor IDs.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    for (tag, fields, required) in [
        (
            "set_watermark_enabled",
            json!({"edit":{"const":"set_watermark_enabled"},"enabled":{"type":"boolean"}}),
            vec!["edit", "enabled"],
        ),
        (
            "set_watermark_anchor",
            json!({"edit":{"const":"set_watermark_anchor"},"watermark_anchor":{"type":"string","enum":["top_left","top_right","bottom_left","bottom_right","center"]}}),
            vec!["edit", "watermark_anchor"],
        ),
        (
            "clear_watermark",
            json!({"edit":{"const":"clear_watermark"}}),
            vec!["edit"],
        ),
    ] {
        edit["allOf"]
            .as_array_mut()
            .expect("edit conditions")
            .push(json!({
            "if":{"properties":{"edit":{"const":tag}},"required":["edit"]},
            "then":{"required":required,"properties":fields,"additionalProperties":false}}));
    }
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} set_watermark_enabled requires ONLY enabled as a real Boolean; set_watermark_anchor requires ONLY watermark_anchor as strict lowercase top_left/top_right/bottom_left/bottom_right/center; clear_watermark takes no fields. They edit existing saved ROOT project watermark state, matching existing show/hide/anchor/remove controls. Both Set operations require Some(watermark), missing NotFound; they never create/choose/replace a path or open/probe/read files. Clear removes only the watermark Option; clearing None is guarded no-op. Other saved path/size/opacity/margin/float payloads and all unrelated project/source/view/preferences stay exact. Root focus only, every ROOT track including empty ones unlocked, open human project-format draft Busy, and shared strong owner/ref/Busy/live/pending admission apply before equality; root track locks are rechecked in the transaction. Complete pure-watermark-family no-ops compare Option presence and every saved slot field bitwise, including NaN/signed-zero floats and literal stored path, so equal/net-no-op requests retain history and async custody. Atomic rollback, one Undo, exact retry and changed notifications remain. All three results are parameterless. Distinct watermark_anchor preserves existing numeric anchor input schemas; no watermark creation, path/resource/file/device or rendering-policy authority is added."
    ));
}

#[cfg(test)]
#[path = "watermark_state/tests.rs"]
mod tests;
