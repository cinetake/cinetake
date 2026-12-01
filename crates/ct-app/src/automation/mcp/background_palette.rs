//! Closed literal palette edit, appended to the existing single automation tool.
use serde_json::{Value, json};
pub(super) fn extend(edit: &mut Value) {
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    let colors = json!({"type":"array","minItems":3,"maxItems":3,"items":{
        "type":"array","minItems":4,"maxItems":4,"items":{"type":"integer","minimum":0,"maximum":255}
    }});
    edit["properties"]
        .as_object_mut()
        .expect("edit properties")
        .entry("colors")
        .or_insert(colors.clone());
    edit["allOf"]
        .as_array_mut()
        .expect("existing edit rules")
        .push(json!({
            "if":{"properties":{"edit":{"const":"set_background_colors"}},"required":["edit"]},
            "then":{"required":["edit","clip","colors"],"properties":{
                "edit":{"const":"set_background_colors"},"clip":clip,"colors":colors
            },"additionalProperties":false}
        }));
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} set_background_colors is an edit_batch operation requiring one positive canonical saved clip ID and colors as EXACTLY three RGBA arrays of four u8 integer channels each. It changes only existing ClipSource::Background.colors, in saved straight-RGBA byte order, without premultiplication, defaults, clamping, palette reordering or parameter edits. No creation or change to kind/speed/angle/scale, timing, source, effects, keys, captions, paths/shaders/settings. Inspect rows add optional background_palette: older missing is unavailable; new replies always include state none for a non-background or state saved with literal colors and kind in existing model Pascal spelling Gradient/Radial/Flow/Waves/Stripes/Bokeh. Readback is not edit permission. Unique current-focus clip/ancestor+track locks and shared strong owner/ref/Busy/live/pending, nonroot fixed-point, atomic rollback/one Undo/retry guards remain. Guarded equal palette is a true no-op, including unrelated legacy floats; no resource/device/render authority is added."
    ));
}
