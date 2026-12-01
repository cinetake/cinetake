//! Strict indexed path geometry operations; the saved progress curve stays exact.
use serde_json::{Value, json};
pub(super) fn extend(edit: &mut Value) {
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    for tag in [
        "set_clip_motion_point",
        "insert_clip_motion_point",
        "remove_clip_motion_point",
    ] {
        let mut fields = json!({"edit":{"const":tag},"clip":clip,"index":super::unsigned_schema()});
        let mut required = vec!["edit", "clip", "index"];
        if tag != "remove_clip_motion_point" {
            fields["x_millipixels"] = super::millipixels_schema();
            fields["y_millipixels"] = super::millipixels_schema();
            required.extend(["x_millipixels", "y_millipixels"]);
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
        "{old} set_clip_motion_point and insert_clip_motion_point require clip,index,x_millipixels,y_millipixels; remove_clip_motion_point requires clip,index. Clip is a positive saved canonical unsigned decimal STRING and index a canonical unsigned STRING. Coordinates are required canonical signed64 STRINGS within +/-100000000, checked before ordinary f32/1000 pixel conversion; no float, omitted axis or clamp. Every operation requires an EXISTING path on one unique CURRENT-focused picture clip with timed_layout absent, local/ancestor locks and shared owner/ref/Busy/live/pending/fixed-point guards, even equality. Set requires index<len and changes only that point's axes, retaining an equal axis's saved zero sign. Insert requires index<=len and caps additions at64; larger saved paths still permit safe updates/removals. Remove requires index<len; removing the last point retains Some(empty path), never implicit Clear. No path creation, progress sampling/time arithmetic/reset or implicit point reordering occurs. The complete saved progress base/keys/times/easing, including custom clocks/nonfinite bits, other points, transforms/audio/source/clocks/partners/captions/UI remain exact. Pure-family complete-path bitwise no-ops after guards retain history/async custody, including unrelated legacy NaN and net insert/remove cancellation. Existing raw bounded motion_path summary is unchanged. Normal atomic rollback, one Undo, stale refs, exact retries and change notifications remain. No source/file/decode/device/renderer access or policy is added."
    ));
}
#[cfg(test)]
#[path = "motion_points/tests.rs"]
mod tests;
