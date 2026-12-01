//! Closed explicit whole-path replacement and removal schemas.
use serde_json::{Value, json};
pub(super) fn extend(edit: &mut Value) {
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    let point = json!({"type":"object","required":["x_millipixels","y_millipixels"],
        "properties":{"x_millipixels":super::millipixels_schema(),"y_millipixels":super::millipixels_schema()},
        "additionalProperties":false});
    let easing =
        json!({"type":"string","enum":["linear","ease_in","ease_out","ease_in_out","hold"]});
    for tag in ["set_clip_motion_path", "clear_clip_motion_path"] {
        let mut fields = json!({"edit":{"const":tag},"clip":clip});
        let mut required = vec!["edit", "clip"];
        if tag == "set_clip_motion_path" {
            fields["points"] = json!({"type":"array","minItems":2,"maxItems":64,"items":point});
            fields["easing"] = easing.clone();
            required.extend(["points", "easing"]);
        }
        edit["allOf"]
            .as_array_mut()
            .expect("edit conditions")
            .push(json!({
                "if":{"properties":{"edit":{"const":tag}},"required":["edit"]},
                "then":{"required":required,"properties":fields,"additionalProperties":false}
            }));
    }
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} set_clip_motion_path requires positive saved clip, points and easing inside edit_batch. points is2..64 objects, each with both required x_millipixels/y_millipixels canonical signed64 decimal STRINGS within +/-100000000 (ordinary f32/1000 pixel offsets from canvas center); no float, omission, clamp or source/world-coordinate inference. Easing is exactly linear/ease_in/ease_out/ease_in_out/hold. This explicitly REPLACES the WHOLE existing saved path with ordinary MotionPath::new(points,positive clip duration), then set_easing; custom old progress values/clocks/easing are replaced. The clip end must be representable. clear_clip_motion_path requires only clip and removes only the path, including malformed legacy points/progress without evaluating them. Both resolve one unique CURRENT-focused picture clip by source.has_video; local/ancestor locks, timed_layout ownership (detach explicitly first), owner/ref/Busy/live/pending/fixed-point guards refuse before equality. Pure path batches compare complete path/progress bits after admission so unrelated legacy NaN cannot create no-op history or revoke async custody. Position/other transform channels, audio, source/global streams/clocks, partners and UI stay; normal atomic rollback, one Undo, stale refs, exact retries and changed notifications remain. Inspect adds optional motion_path: new rows present, older missing unavailable. state none means no stored path; saved contains point_count, first64 stored-order points as exact two-entry pairs with independently nullable canonical finite-f32 strings, points_truncated and progress. progress has required nullable saved base value, key_count, first64 stored-order keys{{time,value,easing}} and keys_truncated; each key value is required nullable finite-f32 text. Raw -0 and finite legacy out-of-UI values stay exact, nonfinite is null; malformed clocks/curves remain raw. This read neither validates nor samples the path, promises setter permission/render position nor deletes truncated data. No child/source/file read, decode, device access, UI mode or renderer-policy change."
    ));
}
#[cfg(test)]
#[path = "clip_motion_path/tests.rs"]
mod tests;
