//! Closed exact-time crop-key branches, leaving all older shared bounds intact.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let ticks = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]*)$","maxLength":19});
    let edge = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,4}|[1-8][0-9]{5}|9[0-4][0-9]{4}|950000)$","maxLength":6});
    let easing =
        json!({"type":"string","enum":["linear","ease_in","ease_out","ease_in_out","hold"]});
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    for tag in [
        "upsert_clip_crop_key",
        "remove_clip_crop_key",
        "set_clip_crop_key_easing",
    ] {
        let mut fields = json!({"edit":{"const":tag},"clip":clip,"time":ticks});
        let mut required = vec!["edit", "clip", "time"];
        if tag == "upsert_clip_crop_key" {
            for name in ["left_ppm", "top_ppm", "right_ppm", "bottom_ppm"] {
                fields[name] = edge.clone();
                required.push(name);
            }
        } else if tag == "set_clip_crop_key_easing" {
            fields["easing"] = easing.clone();
            required.push("easing");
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
        "{old} upsert_clip_crop_key requires clip,time,left_ppm,top_ppm,right_ppm,bottom_ppm; remove_clip_crop_key requires clip,time; set_clip_crop_key_easing requires clip,time,easing. Clip is a unique positive saved CURRENT-focus non-annotation picture ID. All integers are canonical decimal STRINGs; time is exact local ticks0..positive duration inclusive. Each edge is0..950000 PPM and opposing integer sums<=990000 before f32(ppm)/1000000; no clamping, normalization or snapping. All four edges share one key. Base and every saved rectangle must be finite0..0.95 and non-crossing with model minimum visible1%; clocks must be sorted, distinct and in duration. Attached timed_layout refuses until explicit Detach. Existing-key value edits retain easing, new keys use EaseInOut, final-key removal promotes its rectangle to the constant through ordinary model operations. Explicit easing is one of linear/ease_in/ease_out/ease_in_out/hold and requires an existing key. New additions cap64; safe larger-curve updates/removals remain possible. Owner/ref/Busy/live/pending/human-draft, local+ancestor locks, Root fixed-point, atomic rollback/one Undo/retry/notification guards precede equality. Pure crop-key no-ops compare complete channel bits, retaining zero signs/history/async custody despite unrelated legacy NaN. Only crop changes; no source clocks/partners/recipes/audio/view/settings edits. Inspect optional crop_keys{{key_count,keys,keys_truncated}} returns first64 stored-order keys{{time,value,easing}}. Required value is exactly four independently nullable canonical finite-f32 strings in left/top/right/bottom order: finite legacy out-of-domain/-0 stays raw, nonfinite edges are null. Older outer absence is unavailable. Raw projection grants no curve validity, sampling, rendering, readiness or edit permission; truncation never deletes keys."
    ));
}

#[cfg(test)]
#[path = "crop_keys/tests.rs"]
mod tests;
