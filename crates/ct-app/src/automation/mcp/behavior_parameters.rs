//! Closed parameter-only branch with distinct names for the saved behavior row.
use serde_json::{Value, json};

fn amount() -> Value {
    json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,8}|1000000000)$","maxLength":10,
        "description":"Required canonical unsigned integer PPM0..1000000000, stored as ordinary f32(ppm)/1000000 (Properties amount0..1000). No clamp or progress reset."})
}

fn cycles() -> Value {
    json!({"type":"string","pattern":"^(?:[1-9][0-9]{5,7}|100000000)$","maxLength":9,
        "description":"Required canonical unsigned integer PPM100000..100000000, stored as ordinary f32(ppm)/1000000 (Properties cycles0.1..100). No timing or easing change."})
}

pub(super) fn extend(edit: &mut Value) {
    edit["properties"]["behavior_amount_ppm"] = amount();
    edit["properties"]["behavior_cycles_ppm"] = cycles();
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    edit["allOf"].as_array_mut().expect("edit conditions").push(json!({
        "if":{"properties":{"edit":{"const":"set_clip_behavior_parameters"}},"required":["edit"]},
        "then":{"required":["edit","clip","index","behavior_amount_ppm","behavior_cycles_ppm"],"properties":{
            "edit":{"const":"set_clip_behavior_parameters"},"clip":clip,"index":super::unsigned_schema(),
            "behavior_amount_ppm":amount(),"behavior_cycles_ppm":cycles()
        },"additionalProperties":false}
    }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} set_clip_behavior_parameters requires ALL clip,index,behavior_amount_ppm,behavior_cycles_ppm. clip is a positive canonical saved U64 STRING; index is the exact zero-based STORED existing behavior row as a canonical unsigned64 STRING, including rows beyond32. Both distinct prefixed parameter fields are canonical unsigned integer STRINGs: amount0..1000000000 and cycles100000..100000000 PPM, converted by ordinary f32(integer)/1000000 with normal quantization, never clamped. It changes ONLY that row's amount/cycles and never its kind, phase, progress base, any progress key/value/time/easing, row order/count, other rows or any other clip/source/caption field. Actual timed_layout recipes stay allowed and unchanged, as for Add/Remove: these parameters are not owned layout channels. No timing/easing/regeneration/reset or new read DTO is added; existing raw behaviors summaries already return amount/cycles. Resolve one unique CURRENT-focused has_video picture clip with positive duration and an existing index; no kind search, append cap, new row, child/global search, partner expansion or source lookup. Missing rows return NotFound. Current strong owner/ref/focus, local+ancestor locks, unchanged Root-wrapper fixed point and Busy/live/pending/human-draft guards precede equality. Equal resulting f32 values retain old zero signs. Ordered pure parameter batches compare complete saved behavior-vector bits after every guard, so a net unchanged batch creates no history or async invalidation even with unrelated legacy NaNs. Normal atomic rollback, one Undo, changed notifications and exact retry receipts remain. Result returns clip,index. No model/schema/UI/renderer/settings, source/device/output or permission change occurs."
    ));
}

#[cfg(test)]
#[path = "behavior_parameters/tests.rs"]
mod tests;
