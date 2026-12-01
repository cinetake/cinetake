//! Existing noise-removal slot only; amount has its own unshared PPM property.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let amount = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,5}|1000000)$","maxLength":7});
    edit["properties"]["amount_ppm"] = amount.clone();
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({"if":{"properties":{"edit":{"const":"set_clip_noise_removal"}},"required":["edit"]},"then":{"required":["edit","clip","amount_ppm"],"properties":{"edit":{"const":"set_clip_noise_removal"},"clip":super::unsigned_schema(),"amount_ppm":amount},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"clear_clip_noise_removal"}},"required":["edit"]},"then":{"required":["edit","clip"],"properties":{"edit":{"const":"clear_clip_noise_removal"},"clip":super::unsigned_schema()},"additionalProperties":false}}));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows add optional audio_noise_removal: none, finite with required amount as a canonical finite f32 string, or invalid for a nonfinite stored amount. New rows include it; older missing is unavailable. Raw finite legacy/out-of-UI-range values and -0 remain observations, not source/parameter validity, permission or measured noise reduction. set_clip_noise_removal requires clip plus canonical unsigned decimal-string amount_ppm0..1000000, converted through ordinary f32(integer)/1000000. Explicit0 retains a present effect with amount0; clear_clip_noise_removal takes only clip and removes only that slot. No clamp/default or other audio/source/time changes. Core source/unique-target/locks/owner/ref/Busy/live/pending/E22 correction/nonroot fixed-point/atomic one Undo/retry rules remain shared, including true admitted equal/absent no-ops. Existing DSP/model/renderer and all limiter/compressor/ducking bounds are unchanged; no model/native acquisition, file/device/output or source authority is introduced."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn noise_removal_schema_is_closed_and_keeps_other_audio_bounds_exact() {
        let mut schema = json!({"properties":{},"allOf":[]});
        super::super::track_ducking::extend(&mut schema);
        super::super::clip_limiter::extend(&mut schema);
        super::super::clip_compressor::extend(&mut schema);
        let old = schema.clone();
        extend(&mut schema);
        let conditions = schema["allOf"].as_array().unwrap();
        let old_conditions = old["allOf"].as_array().unwrap();
        assert_eq!(
            &conditions[..old_conditions.len()],
            old_conditions.as_slice()
        );
        for (key, value) in old["properties"].as_object().unwrap() {
            assert_eq!(&schema["properties"][key], value);
        }
        let set = &conditions[old_conditions.len()]["then"];
        assert_eq!(set["additionalProperties"], false);
        assert_eq!(set["required"], json!(["edit", "clip", "amount_ppm"]));
        assert_eq!(
            set["properties"]["amount_ppm"]["pattern"],
            "^(?:0|[1-9][0-9]{0,5}|1000000)$"
        );
        let clear = &conditions[old_conditions.len() + 1]["then"];
        assert_eq!(clear["additionalProperties"], false);
        assert_eq!(clear["required"], json!(["edit", "clip"]));
    }
}
