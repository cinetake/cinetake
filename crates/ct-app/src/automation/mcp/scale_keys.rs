//! Closed scale-key branches; existing shared scalar/time/easing rules stay.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let time = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]*)$","maxLength":19});
    let scale = json!({
        "type":"string", "pattern":"^(?:[1-9][0-9]{4,6}|1[0-9]{7}|20000000)$", "maxLength":8
    });
    let easing =
        json!({"type":"string","enum":["linear","ease_in","ease_out","ease_in_out","hold"]});
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    for tag in [
        "upsert_clip_scale_key",
        "remove_clip_scale_key",
        "set_clip_scale_key_easing",
    ] {
        let mut fields = json!({"edit":{"const":tag},"clip":clip,"time":time});
        let mut required = vec!["edit", "clip", "time"];
        if tag == "upsert_clip_scale_key" {
            fields["scale_ppm"] = scale.clone();
            required.push("scale_ppm");
        } else if tag == "set_clip_scale_key_easing" {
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
        "{old} upsert_clip_scale_key requires clip,time,scale_ppm; remove_clip_scale_key requires clip,time; set_clip_scale_key_easing requires clip,time,easing. Use canonical decimal STRING positive saved ClipId, exact clip-relative ticks0..duration inclusive and unsigned scale_ppm10000..20000000 (1000000 is1), or strict lowercase easing linear/ease_in/ease_out/ease_in_out/hold. Scale is ordinary f32(ppm)/1000000 without clamping/defaults; large adjacent integers can coincide. Only the saved scale channel changes. Existing values retain easing, new keys use EaseInOut, explicit easing requires an existing key, and final-key removal promotes its saved value as ordinary UI. Current-focus unique picture identity, positive duration, local/ancestor locks, fixed-point scope, owner/ref/Busy/live/pending/human-draft, atomic rollback/one Undo/retry apply before equality. Saved timed_layout requires explicit Detach first. Base and every scale key must be finite; keys sorted, distinct and within duration. Finite legacy out-of-UI values remain literal. Additions beyond64 refuse while safe larger-curve updates/removals remain possible. Complete pure-scale-key equal batches preserve saved bits, history and async custody even with unrelated legacy NaN. Constant setters still refuse authored keys. Inspect adds optional scale_keys{{key_count,keys,keys_truncated}}; old omission is unavailable. First64 stored-order keys include raw exact time, required nullable finite-f32 value (nonfinite null, -0/out-of-domain literal) and easing. Raw metadata does not sample/qualify curves or claim renderer/source/permission proof; no source/partner/recipe/other-channel/UI/settings edits or file access."
    ));
}

#[cfg(test)]
#[path = "scale_keys/tests.rs"]
mod tests;
