//! Independent closed corner-key branches; existing shared schemas stay exact.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    let corner = json!({"type":"string","pattern":"^[0-3]$","maxLength":1});
    let time = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]*)$","maxLength":19});
    let coordinate = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,5}|[12][0-9]{6}|3000000|-[1-9][0-9]{0,5}|-1[0-9]{6}|-2000000)$","maxLength":8});
    let easing =
        json!({"type":"string","enum":["linear","ease_in","ease_out","ease_in_out","hold"]});
    for tag in [
        "upsert_clip_corner_key",
        "remove_clip_corner_key",
        "set_clip_corner_key_easing",
    ] {
        let mut fields =
            json!({"edit":{"const":tag},"clip":clip,"corner_index":corner,"time":time});
        let mut required = vec!["edit", "clip", "corner_index", "time"];
        if tag == "upsert_clip_corner_key" {
            fields["x_ppm"] = coordinate.clone();
            fields["y_ppm"] = coordinate.clone();
            required.extend(["x_ppm", "y_ppm"]);
        } else if tag == "set_clip_corner_key_easing" {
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
        "{old} upsert_clip_corner_key requires clip,corner_index,time,x_ppm,y_ppm; remove_clip_corner_key requires clip,corner_index,time; set_clip_corner_key_easing requires clip,corner_index,time,easing. All integer fields are canonical decimal STRINGs. Positive unique saved current-focus picture clip, corner_index0..3 in TL/TR/BR/BL order, exact nonnegative clip-relative ticks0..positive duration inclusive and both signed coordinates -2000000..3000000 are required. Coordinates store ordinary f32(ppm)/1000000 with possible quantization, no clamp or quad-validity claim. The pin must ALREADY exist (missing NotFound); no implicit creation or RemovePin. Only the chosen point channel is admitted: finite base, finite strictly ordered/distinct in-duration keys; no sorting/normalization of legacy curves. Actual timed_layout must be absent after explicit Detach. Other3points and every other field/source/partner/audio/recipe remain exact. Existing-key updates retain easing; new keys use EaseInOut; removal uses ordinary model final-key promotion to this point's constant. Explicit easing requires an existing key (missing NotFound), with strict linear/ease_in/ease_out/ease_in_out/hold. New additions cap64 per point; safe larger-curve updates/removals/easing remain allowed. Local+ancestor locks, Root fixed-point, strong owner/ref/Busy/live/pending/human-draft, atomic rollback/one Undo/retry/changed notification apply before equality. A pure corner-key batch compares the complete saved pin slot bits after guards; true no-ops retain zero signs/history/async custody even with unrelated legacy NaN. Existing optional raw corner_pin summary stays unchanged: count/base/first-last saved clocks are metadata, not full keys, sampling, validity, readiness or edit permission. Existing degenerate/nonconvex quad warnings and renderer refusal/invisibility policy remain."
    ));
}

#[cfg(test)]
#[path = "corner_keys/tests.rs"]
mod tests;
