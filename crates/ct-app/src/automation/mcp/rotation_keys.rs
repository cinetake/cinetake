//! Strict exact-time saved rotation-key edits; shared schemas stay unchanged.
use serde_json::{Value, json};
pub(super) fn extend(edit: &mut Value) {
    let time = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]*)$","maxLength":19});
    let rotation = json!({"type":"string","pattern":"^(?:0|-?(?:[1-9][0-9]{0,5}|[12][0-9]{6}|3[0-5][0-9]{5}|3600000))$","maxLength":8});
    let easing =
        json!({"type":"string","enum":["linear","ease_in","ease_out","ease_in_out","hold"]});
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    for tag in [
        "upsert_clip_rotation_key",
        "remove_clip_rotation_key",
        "set_clip_rotation_key_easing",
    ] {
        let mut fields = json!({"edit":{"const":tag},"clip":clip,"time":time});
        let mut required = vec!["edit", "clip", "time"];
        if tag == "upsert_clip_rotation_key" {
            fields["millidegrees"] = rotation.clone();
            required.push("millidegrees");
        } else if tag == "set_clip_rotation_key_easing" {
            fields["easing"] = easing.clone();
            required.push("easing");
        }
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
        "{old} upsert_clip_rotation_key requires clip,time,millidegrees; remove_clip_rotation_key requires clip,time; set_clip_rotation_key_easing requires clip,time,easing. Clip is a positive unique saved current-focus picture ClipId; clip/time/millidegrees are canonical decimal STRINGs, time is exact clip-relative ticks0..duration inclusive, duration must be positive, and millidegrees is signed -3600000..3600000 with ordinary f32/1000 degrees, no wrap/clamp/default/FPS snap. Easing is strict linear/ease_in/ease_out/ease_in_out/hold and changes only one EXISTING key; missing easing key refuses. New keys use EaseInOut; value updates retain easing and equal resulting values retain exact stored bits including -0. Stored rotation base and all keys must be finite, ordered, distinct and within duration; attached timed_layout refuses until explicit Detach. New additions at64 refuse; safe updates/removals of larger legacy curves remain possible. Removal uses ordinary model semantics, promoting the last removed animated value to constant when no keys remain. Only rotation changes, without partner expansion, source I/O or changes to other channels/recipes/effects/clocks/audio/UI. Existing owner/ref/local+ancestor locks/Busy/live/pending/human-draft/fixed-point/atomic rollback/one Undo/retry/changed-notification guards precede equality. Pure rotation-key no-ops preserve history/async custody even with unrelated legacy NaN. Old set_clip_rotation still refuses every authored key. Inspect adds optional rotation_keys{{key_count,keys,keys_truncated}}; older absence is unknown. The first64 stored-order raw keys contain time,value,easing; value is REQUIRED nullable exact canonical finite ClipPoseValue text including legacy out-of-UI/-0, or null for nonfinite. Truncation never deletes data; raw readback makes no validity/sampling/rendering/permission/source claim."
    ));
}
#[cfg(test)]
#[path = "rotation_keys/tests.rs"]
mod tests;
