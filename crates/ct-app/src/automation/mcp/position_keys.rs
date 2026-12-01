//! Operation-local position-key schemas retain all shared field rules.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let time = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]*)$","maxLength":19});
    let easing =
        json!({"type":"string","enum":["linear","ease_in","ease_out","ease_in_out","hold"]});
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    for tag in [
        "upsert_clip_position_key",
        "remove_clip_position_key",
        "set_clip_position_key_easing",
    ] {
        let mut fields = json!({"edit":{"const":tag},"clip":clip,"time":time});
        let mut required = vec!["edit", "clip", "time"];
        if tag == "upsert_clip_position_key" {
            fields["x_millipixels"] = super::millipixels_schema();
            fields["y_millipixels"] = super::millipixels_schema();
            required.extend(["x_millipixels", "y_millipixels"]);
        } else if tag == "set_clip_position_key_easing" {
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
        "{old} upsert_clip_position_key requires clip,time,x_millipixels,y_millipixels; remove_clip_position_key requires clip,time; set_clip_position_key_easing requires clip,time,easing. All IDs/ticks/coordinates are canonical decimal STRINGs: saved positive unique current-focus picture ClipId, exact clip-relative ticks0..duration inclusive, both signed coordinates within -100000000..100000000, ordinary f32/1000 conversion with possible quantization. Easing is linear/ease_in/ease_out/ease_in_out/hold and changes only an EXISTING key (missing NotFound). Updates preserve easing, new keys use EaseInOut; removal uses ordinary model final-key promotion. Positive duration, finite base pair and finite sorted distinct in-duration saved keys are required; no normalization. Any timed_layout requires explicit Detach before these commands. Additions beyond64 refuse; safe updates/removals on larger curves remain possible. Every local/ancestor lock, focus fixed-point, owner/ref/Busy/live/pending/human-draft/atomic rollback/one Undo/retry/changed-notification guard applies before equality. Pure-key equal batches retain bits/history/async custody even with unrelated legacy NaN. Other fields/curves/clocks/sources/UI/settings stay unchanged. Inspect adds optional position_keys{{key_count,keys,keys_truncated}}; new rows include it, older omission is unavailable. First64 stored-order keys report raw signed time, easing and REQUIRED exact2 value array of independently nullable canonical finite-f32 strings, preserving legacy finite values/-0; each nonfinite component is null. Raw readback makes no validation, permission, sampling or render assertion and does no source/file/child access."
    ));
}

#[cfg(test)]
#[path = "position_keys/tests.rs"]
mod tests;
