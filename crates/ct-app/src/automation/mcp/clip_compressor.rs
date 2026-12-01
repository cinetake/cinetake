//! One existing whole compressor slot; no new DSP or widened old condition.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let threshold = json!({"type":"string","pattern":"^(?:0|-(?:[1-9][0-9]{0,3}|[1-5][0-9]{4}|60000))$","maxLength":6});
    let ratio =
        json!({"type":"string","pattern":"^(?:[1-9][0-9]{3}|1[0-9]{4}|20000)$","maxLength":5});
    let attack =
        json!({"type":"string","pattern":"^(?:[1-9][0-9]{2,4}|1[0-9]{5}|200000)$","maxLength":6});
    let release =
        json!({"type":"string","pattern":"^(?:[1-9][0-9]{1,2}|1[0-9]{3}|2000)$","maxLength":4});
    let positive_db = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,3}|1[0-9]{4}|2[0-3][0-9]{3}|24000)$","maxLength":5});
    // Called after old ducking/limiter: widen only shared threshold to its union.
    edit["properties"]["threshold_millidb"] = json!({"type":"string","pattern":"^(?:0|-(?:[1-9][0-9]{0,3}|[1-6][0-9]{4}|70000))$","maxLength":6});
    for (field, schema) in [
        ("ratio_milli", &ratio),
        ("attack_micros", &attack),
        ("makeup_millidb", &positive_db),
        ("knee_millidb", &positive_db),
    ] {
        edit["properties"][field] = schema.clone();
    }
    // Shared global release_ms remains exactly the existing1..5000 union.
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({"if":{"properties":{"edit":{"const":"set_clip_compressor"}},"required":["edit"]},"then":{"required":["edit","clip","threshold_millidb","ratio_milli","attack_micros","release_ms","makeup_millidb","knee_millidb"],"properties":{"edit":{"const":"set_clip_compressor"},"clip":super::unsigned_schema(),"threshold_millidb":threshold,"ratio_milli":ratio,"attack_micros":attack,"release_ms":release,"makeup_millidb":positive_db.clone(),"knee_millidb":positive_db},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"clear_clip_compressor"}},"required":["edit"]},"then":{"required":["edit","clip"],"properties":{"edit":{"const":"clear_clip_compressor"},"clip":super::unsigned_schema()},"additionalProperties":false}}));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows add optional audio_compressor: none, finite with ALL required threshold_db/ratio/attack_ms/release_ms/makeup_db/knee_db canonical finite f32 strings, or invalid if any saved value is nonfinite. New replies always include it; older missing is unavailable. Finite legacy/out-of-UI-range values and -0 remain raw observations, not parameter/source validity, setter permission or effective loudness. set_clip_compressor requires clip and the complete canonical decimal-string configuration: threshold_millidb-60000..0, ratio_milli1000..20000, attack_micros100..200000, release_ms10..2000, makeup_millidb0..24000 and knee_millidb0..24000. Bounds precede f32 conversions: dB/ratio/attack divide integer by1000 (attack becomes ms), release is exact integer ms. No defaults/partial update/clamping or unrelated audio/source/time changes. clear_clip_compressor takes only clip. Shared global threshold is union-70000..0, while exact old ducking-70000..-10000 and new compressor-60000..0 conditional bounds remain. Global release stays1..5000; old limiter/ducking local bounds remain. Core source/unique-target/lock/owner/ref/Busy/live/pending/E22 correction/nonroot fixed-point/atomic one Undo/retry rules remain; existing model/DSP/renderer, resource/source/file/device/output authority are unchanged."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compressor_schema_preserves_ducking_limiter_and_shared_release_bounds() {
        let mut schema = json!({"properties":{},"allOf":[]});
        super::super::track_ducking::extend(&mut schema);
        super::super::clip_limiter::extend(&mut schema);
        let old = schema["allOf"].as_array().unwrap().clone();
        let release = schema["properties"]["release_ms"].clone();
        extend(&mut schema);
        let conditions = schema["allOf"].as_array().unwrap();
        assert_eq!(&conditions[..old.len()], old.as_slice());
        assert_eq!(schema["properties"]["release_ms"], release);
        assert_eq!(
            old[0]["then"]["properties"]["threshold_millidb"]["pattern"],
            "^-(?:[1-6][0-9]{4}|70000)$"
        );
        assert_eq!(
            old[2]["then"]["properties"]["release_ms"]["pattern"],
            "^(?:[1-9][0-9]{0,2}|1000)$"
        );
        let set = &conditions[old.len()]["then"];
        assert_eq!(set["additionalProperties"], false);
        assert_eq!(set["required"].as_array().unwrap().len(), 8);
        assert_eq!(
            set["properties"]["threshold_millidb"]["pattern"],
            "^(?:0|-(?:[1-9][0-9]{0,3}|[1-5][0-9]{4}|60000))$"
        );
        assert_eq!(
            conditions[old.len() + 1]["then"]["required"],
            json!(["edit", "clip"])
        );
        assert_eq!(
            conditions[old.len() + 1]["then"]["additionalProperties"],
            false
        );
    }
}
