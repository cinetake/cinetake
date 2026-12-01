//! Closed schemas for existing clip volume-envelope model operations.
use serde_json::{Value, json};
pub(super) fn extend(edit: &mut Value) {
    let ticks = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]*)$","maxLength":19});
    let gain = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,5}|[1-3][0-9]{6}|4000000)$","maxLength":7});
    let easing =
        json!({"type":"string","enum":["linear","ease_in","ease_out","ease_in_out","hold"]});
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    // Existing shared gain/time/easing definitions belong to their original edits.
    for tag in [
        "upsert_clip_gain_key",
        "remove_clip_gain_key",
        "set_clip_gain_key_easing",
    ] {
        let mut fields = json!({"edit":{"const":tag},"clip":clip,"time":ticks});
        let mut required = vec!["edit", "clip", "time"];
        if tag == "upsert_clip_gain_key" {
            fields["gain_ppm"] = gain.clone();
            required.push("gain_ppm");
        } else if tag == "set_clip_gain_key_easing" {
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
        "{old} upsert_clip_gain_key requires clip,time,gain_ppm; remove_clip_gain_key requires clip,time; set_clip_gain_key_easing requires clip,time,easing. Clip is a positive saved ClipId and time is exact clip-local ticks0..duration inclusive, both canonical decimal STRINGS; duration must be positive. gain_ppm is a required canonical unsigned decimal STRING0..4000000, unity1000000, bounded before ordinary f32(ppm)/1000000; no default, clamp, dB or float argument. Easing is exactly linear/ease_in/ease_out/ease_in_out/hold and requires an existing key (otherwise NotFound). The unique CURRENT-focused source.has_audio clip must be unlocked locally and through ancestors; owner/ref/Busy/live/pending/fixed-point guards precede equality. Base and all old volume values must be finite, keys ordered/distinct/in-duration; finite legacy out-of-UI values remain untouched. Upsert uses ordinary set_at(time,value,true), preserving an existing key's easing and using EaseInOut for a new key. New additions are capped64; safe updates/removals of larger curves remain allowed. Missing-key removal and equal admitted edits are true pure-gain-key no-ops preserving bits/history/async custody, even with unrelated legacy NaN. Final-key removal promotes the ordinary model value. Only clip.audio.volume changes; timed_layout recipes and visual transforms, fades/effects/keep_pitch/pitch, source/global streams/clocks, partners and UI stay. Existing static set_clip_gain still refuses authored volume keys. Atomic rollback, one Undo, exact retry and ordinary changed notifications remain. Inspect adds optional audio_gain_keys{{key_count,keys,keys_truncated}}: new rows present, older missing unavailable. First64 keys retain saved order, exact signed ticks, easing and required nullable canonical finite-f32 text value, including -0/legacy values; nonfinite explicit null. Raw readback does not validate/sample a curve or imply setter permission, level/peak/clipping, effective audio or source availability. No source read/decode/file/path/child/device access is introduced."
    ));
}
#[cfg(test)]
#[path = "gain_keys/tests.rs"]
mod tests;
