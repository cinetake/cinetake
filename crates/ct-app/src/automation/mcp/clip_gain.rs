//! Add only constant clip gain to the existing typed edit schema and help.
use serde_json::{Value, json};

use super::protocol;

pub(super) fn extend(edit: &mut Value) {
    let gain = json!({
        "type":"string", "pattern":"^(?:0|[1-9][0-9]{0,5}|[1-3][0-9]{6}|4000000)$",
        "maxLength":7,
        "description":format!(
            "Required canonical integer PPM from 0 through {}. 1000000 is unity. Bounds precede ordinary f32(ppm)/{} conversion; values can quantize. Only constant clip volume, with no floating argument, dB mapping, clamp or authored-key replacement.",
            protocol::MAX_CLIP_GAIN_PPM, protocol::CLIP_GAIN_PPM_DENOMINATOR
        )
    });
    edit["properties"]["gain_ppm"] = gain.clone();
    edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions")
        .push(json!({
            "if":{"properties":{"edit":{"const":"set_clip_gain"}},"required":["edit"]},
            "then":{"required":["edit","clip","gain_ppm"],"properties":{
                "edit":{"const":"set_clip_gain"},"clip":super::unsigned_schema(),"gain_ppm":gain
            },"additionalProperties":false}
        }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows include optional audio_gain describing only the containing clip's saved audio.volume. New rows always include it; older missing is unavailable. A constant state has required linear_gain as exact canonical finite f32 text, preserving -0 and finite legacy negative/out-of-domain values. Any authored volume keys yield custom without scanning or sampling; nonfinite constants yield invalid. Readback is raw, not measured/effective audio, dB, source availability or setter permission. set_clip_gain is an edit_batch operation with required canonical unsigned decimal-string clip and gain_ppm0..4000000.1000000 is unity. Bound checks precede ordinary f32(ppm)/1000000 conversion; there is no float/dB argument, normalization or clamp. It resolves one unique CURRENT-focused has_audio clip. Authored volume keys, missing/ambiguous IDs, local/ancestor locks and existing Busy/live/pending guards refuse even equality. Only audio.volume.value changes; fades/effects/pitch/keep_pitch, source/streams/time/sync and other channels stay. Equal admitted resulting f32 gain is a true no-op retaining existing bits/history/async authority. Non-root batches also retain the checked unchanged Root-wrapper fixed point. Current references, atomic rollback, one Undo, exact retry and ordinary change notifications remain. No partner expansion, file/probe/source-ASR change, playback action, device access or new export-path permission is introduced."
    ));
}
