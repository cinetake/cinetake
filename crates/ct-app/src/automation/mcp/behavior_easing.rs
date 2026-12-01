//! One closed behavior-row easing branch without changing shared schemas.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    edit["allOf"].as_array_mut().expect("edit conditions").push(json!({
        "if":{"properties":{"edit":{"const":"set_clip_behavior_easing"}},"required":["edit"]},
        "then":{"required":["edit","clip","index","easing"],"properties":{
            "edit":{"const":"set_clip_behavior_easing"},"clip":clip,"index":super::unsigned_schema(),
            "easing":{"type":"string","enum":["linear","ease_in","ease_out","ease_in_out","hold"]}},
            "additionalProperties":false}}));
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} set_clip_behavior_easing requires ONLY clip,index,easing. clip/index are canonical unsigned64 decimal STRINGs; clip is one positive unique saved CURRENT-focus has_video picture ID, index is the exact zero-based stored behavior row (above32 allowed), missing row NotFound. Easing is strict lowercase linear/ease_in/ease_out/ease_in_out/hold. Like the existing behavior UI control, it sets the outgoing easing of ALL EXISTING progress keys in just that row; it does not create keys, sample/validate/sort/remap timestamps or apply numeric parameter/timing policy. An existing row with zero keys is a true guarded no-op. Progress base/key times/values, kind/phase/amount/cycles, all other rows/clip/source/partner/audio fields and any actual timed_layout recipe stay exact. Positive duration, local+ancestor locks, Root-wrapper fixed point, strong owner/ref/Busy/live/pending/human-draft/atomic rollback/one Undo/retry/changed-notification admission remain before equality. Pure behavior-family batches (Add/Remove/Easing) compare the complete saved behavior vectors bitwise, preserving zero signs/history/async custody for true no-ops even with retained or unrelated legacy NaN. Existing bounded raw behaviors summary is unchanged; it does not expose each key easing or confer sampling/render/readiness/edit permission. Result returns clip and index."
    ));
}

#[cfg(test)]
#[path = "behavior_easing/tests.rs"]
mod tests;
