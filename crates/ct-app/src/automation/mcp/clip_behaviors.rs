//! Strict closed branches for the existing behavior preset constructor/removal.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    let kind = json!({"type":"string","enum":["fade","pop","slide","typewriter","pulse","shake"]});
    let phase = json!({"type":"string","enum":["entry","during","exit"]});
    let index = super::unsigned_schema();
    for (tag, fields, required) in [
        (
            "add_clip_behavior",
            json!({"edit":{"const":"add_clip_behavior"},"clip":clip,"behavior_kind":kind,"behavior_phase":phase}),
            vec!["edit", "clip", "behavior_kind", "behavior_phase"],
        ),
        (
            "remove_clip_behavior",
            json!({"edit":{"const":"remove_clip_behavior"},"clip":clip,"index":index}),
            vec!["edit", "clip", "index"],
        ),
    ] {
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
        "{old} add_clip_behavior requires clip,behavior_kind,behavior_phase and appends the ordinary Behavior::new default preset unchanged: strict lowercase behavior_kind fade/pop/slide/typewriter/pulse/shake and behavior_phase entry/during/exit. Its distinct argument names preserve all existing global kind schemas. It accepts no amount/cycles/progress override. Append cap32; duplicate kind/phase rows are allowed. remove_clip_behavior requires clip,index and removes that exact zero-based STORED row, not a kind search; indices in an ordered batch refer to the current candidate after previous operations. Missing index refuses NotFound; safe removals above32 or of invalid legacy parameter/progress data are allowed. clip is a canonical unsigned decimal STRING positive saved current-focus unique picture ID (has_video, including annotations); index is a canonical unsigned64 STRING. Both require positive duration, local+ancestor unlocked scope and unchanged Root-wrapper fixed point. Existing strong owner/ref/Busy/live/pending/human-draft, atomic rollback/one Undo/retry/changed-notification guards precede equality. Results include clip and index. Only the behavior vector changes; other channels, source clocks, recipes, audio, UI and settings stay exact. Pure behavior batches compare complete behavior-vector bits after guards, so a net unchanged batch preserves history/async custody even with unrelated legacy NaN. Inspect optional behaviors{{behavior_count,behaviors,behaviors_truncated}} projects first32 stored-order rows{{index,kind,phase,amount,cycles,progress}}; amount/cycles are required independently nullable canonical finite-f32 strings preserving -0/out-of-domain, nonfinite null. progress is raw {{value,key_count,first_key,last_key}} with required nullable base value and first/last SAVED ticks (null when no keys), without scanning/validating/sampling or exposing the full curve. Earlier missing outer summaries are unavailable. Metadata gives no renderer/readiness/edit permission; truncation never changes stored rows."
    ));
}

#[cfg(test)]
#[path = "clip_behaviors/tests.rs"]
mod tests;
