//! Root canvas color is independent of procedural Background clip palettes.
use serde_json::{Value, json};
pub(super) fn extend(edit: &mut Value) {
    edit["allOf"].as_array_mut().expect("edit conditions").push(json!({
        "if":{"properties":{"edit":{"const":"set_canvas_background"}},"required":["edit"]},
        "then":{"required":["edit","rgba"],"properties":{
            "edit":{"const":"set_canvas_background"},"rgba":super::rgba_schema()},"additionalProperties":false}
    }));
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} set_canvas_background inside edit_batch requires ONLY rgba, exactly four integer bytes0..255. It addresses ROOT project settings.background, not a procedural Background clip or app preference. Child focus refuses without navigation; every ROOT track, including empty tracks, must be unlocked. Strong owner/current ref/Busy/live/pending/scope guards run before equality. Only the saved root canvas RGBA changes; other project settings, watermark, clips/captions/source/streams/clocks, app settings and UI stay. Pure canvas-background batches compare final RGBA after every guard before whole-Project equality, so equal/net-no-op requests retain bits/history/async custody even with unrelated legacy NaN. Atomic rollback, one Undo, exact retry, stale refs and ordinary change notifications remain. SetCanvasBackground result has no parameters. Inspect includes optional canvas_background: new replies always contain the exact saved ROOT four-byte RGBA, even in child focus and while busy/locked; older omission is unavailable. No normalization or rendering/effective-color inference occurs. No file/device/audio/resource/grant or watermark authority is added; existing set_background_colors clip semantics remain unchanged."
    ));
}
#[cfg(test)]
#[path = "canvas_background/tests.rs"]
mod tests;
