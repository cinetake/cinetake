//! One closed path-easing branch, retaining every established shared field rule.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    edit["allOf"]
        .as_array_mut()
        .expect("edit conditions")
        .push(json!({
        "if":{"properties":{"edit":{"const":"set_clip_motion_path_easing"}},"required":["edit"]},
        "then":{"required":["edit","clip","easing"],"properties":{
            "edit":{"const":"set_clip_motion_path_easing"},"clip":clip,
            "easing":{"type":"string","enum":["linear","ease_in","ease_out","ease_in_out","hold"]}},
            "additionalProperties":false}}));
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} set_clip_motion_path_easing requires ONLY clip,easing. clip is a positive canonical unsigned64 decimal STRING resolving one unique existing current-focus picture with positive duration, unlocked local/ancestors and actual timed_layout None after explicit Detach. Easing is exactly lowercase linear/ease_in/ease_out/ease_in_out/hold. An existing path is required (missing NotFound); it never creates, clears or resets a path. Like motion_canvas's existing MotionPath::set_easing control, it changes ALL stored progress-key easing values, including the last key, and nothing else. Zero keys is a guarded true no-op. Points, progress base/key times/values, signed-zero/nonfinite bits, other clip/source/partner/audio/recipe/UI/settings fields remain exact. No progress evaluation, timestamp/finite/order/count validation, remapping, key generation, sorting or numeric/timing policy is imposed by easing alone. Existing strong owner/ref/Busy/live/pending/fixed-point/atomic rollback/one Undo/retry/changed-notification rules apply before equality. Complete pure-path family batches, including mixed indexed point/easing edits, compare full path bits after all guards so true no-ops retain history/async custody despite retained/unrelated legacy NaN. Existing raw path summary is unchanged; it makes no new sampling/render/readiness or edit-permission promise. Result returns clip."
    ));
}

#[cfg(test)]
#[path = "path_easing/tests.rs"]
mod tests;
