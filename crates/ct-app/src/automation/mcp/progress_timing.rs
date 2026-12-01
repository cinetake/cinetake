//! Closed behavior/path timing inputs without changing shared start/duration rules.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    let start = json!({"type":"string","pattern":"^(?:0|-?(?:[1-9][0-9]{0,11}|1[0-9]{12}|2[0-4][0-9]{11}|25[0-3][0-9]{10}|25400[0-9]{8}|25401[0-5][0-9]{7}|2540160000000))$","maxLength":14});
    let duration = json!({"type":"string","pattern":"^(?:705[6-9][0-9]{2}|70[6-9][0-9]{3}|7[1-9][0-9]{4}|[89][0-9]{5}|[1-9][0-9]{6,11}|1[0-9]{12}|2[0-4][0-9]{11}|25[0-3][0-9]{10}|25400[0-9]{8}|25401[0-5][0-9]{7}|2540160000000)$","maxLength":13});
    for (tag, fields, required) in [
        (
            "set_clip_behavior_timing",
            json!({"edit":{"const":"set_clip_behavior_timing"},"clip":clip,"index":super::unsigned_schema(),"start":start,"duration":duration}),
            vec!["edit", "clip", "index", "start", "duration"],
        ),
        (
            "set_clip_motion_path_duration",
            json!({"edit":{"const":"set_clip_motion_path_duration"},"clip":clip,"duration":duration}),
            vec!["edit", "clip", "duration"],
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
        "{old} set_clip_behavior_timing requires ONLY clip,index,start,duration; set_clip_motion_path_duration requires ONLY clip,duration. All integers are canonical decimal STRING ticks/IDs. Behavior start is -2540160000000..2540160000000 ticks (+/-3600s); both durations705600..2540160000000 ticks (1ms..3600s). Index is exact stored zero-based behavior row, including above32; missing row/path NotFound. Both require existing progress with2..64 strictly increasing distinct keys, finite base and every saved key value. Constant/one-key/oversized/malformed curves refuse even equality, without sorting/dropping/normalizing. Checked i128 affine mapping is new_start + round_nearest_nonnegative((old_time-old_first)*new_duration/(old_last-old_first)), ties upward on the nonnegative offset. Behavior takes explicit new_start; path keeps its exact existing FIRST local key tick and changes only span. Exact first/last endpoints and all values/base/easing/other fields remain; overflow or any rounded duplicate/nonincreasing clock refuses atomically. No fps, source, word-time conversion or within-clip clock clamp is imposed. Actual behavior layout recipe stays exact; motion path requires actual timed_layout None after explicit Detach. Unique positive current-focus picture/duration, local+ancestor locks, strong owner/ref/Busy/live/pending/fixed-point, atomic rollback/one Undo/retry/notify remain before equality. Complete pure behavior/path family no-ops compare bitwise saved slots, including mixed timing batches, preserving old zero signs/history/async custody despite unrelated NaN. Other rows/path points/clip/source/partners/audio/UI/settings remain exact. Existing raw metadata is unchanged and grants no sampling/render/readiness/edit permission."
    ));
}

#[cfg(test)]
#[path = "progress_timing/tests.rs"]
mod tests;
