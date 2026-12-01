//! Existing clip limiter only; shared release property retains old ducking bounds.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let ceiling = json!({"type":"string","pattern":"^(?:0|-(?:[1-9][0-9]{0,3}|1[0-9]{4}|2[0-3][0-9]{3}|24000))$","maxLength":6});
    let release = json!({"type":"string","pattern":"^(?:[1-9][0-9]{0,2}|1000)$","maxLength":4});
    edit["properties"]["ceiling_millidb"] = ceiling.clone();
    // Called AFTER track_ducking: global union1..5000, exact per-op bounds below.
    edit["properties"]["release_ms"] =
        json!({"type":"string","pattern":"^(?:[1-9][0-9]{0,2}|[1-4][0-9]{3}|5000)$","maxLength":4});
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({
        "if":{"properties":{"edit":{"const":"set_clip_limiter"}},"required":["edit"]},
        "then":{"required":["edit","clip","ceiling_millidb","release_ms"],"properties":{
            "edit":{"const":"set_clip_limiter"},"clip":super::unsigned_schema(),"ceiling_millidb":ceiling,"release_ms":release
        },"additionalProperties":false}
    }));
    conditions.push(json!({
        "if":{"properties":{"edit":{"const":"clear_clip_limiter"}},"required":["edit"]},
        "then":{"required":["edit","clip"],"properties":{
            "edit":{"const":"clear_clip_limiter"},"clip":super::unsigned_schema()
        },"additionalProperties":false}
    }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows add optional audio_limiter: state none, finite with BOTH required ceiling_db/release_ms canonical finite f32 strings, or invalid when either saved value is nonfinite. New replies always include it; an older omission is unavailable. Raw -0 and finite out-of-UI-range values remain literal observations, without source/parameter validity, edit permission or effective loudness inference. set_clip_limiter in edit_batch requires clip plus ceiling_millidb canonical signed string-24000..0 and release_ms canonical unsigned string1..1000. Bounds precede f32(integer)/1000 dB and exact integer-millisecond conversion; no clamp/default/partial update occurs. clear_clip_limiter takes only clip. These change only the existing whole clip limiter slot under the core's normal source/unique-target/lock/owner/reference/Busy/live/pending/E22 correction/fixed-point/atomic one Undo/retry rules. Shared global release_ms admits the union1..5000, while the unchanged track-ducking conditional retains50..5000 and clip limiter retains1..1000. Existing DSP/model/renderer and other audio/source/time fields stay; no new effect, file/device/output or source authority is added."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limiter_schema_keeps_ducking_release_conditional_and_closes_both_new_variants() {
        let mut schema = json!({"properties":{},"allOf":[]});
        super::super::track_ducking::extend(&mut schema);
        let old_conditions = schema["allOf"].as_array().unwrap().clone();
        let old_release = old_conditions[0]["then"]["properties"]["release_ms"].clone();
        extend(&mut schema);
        let conditions = schema["allOf"].as_array().unwrap();
        assert_eq!(
            &conditions[..old_conditions.len()],
            old_conditions.as_slice()
        );
        assert_eq!(
            old_release["pattern"],
            "^(?:[5-9][0-9]|[1-9][0-9]{2}|[1-4][0-9]{3}|5000)$"
        );
        let set = &conditions[old_conditions.len()]["then"];
        assert_eq!(set["additionalProperties"], false);
        assert_eq!(
            set["required"],
            json!(["edit", "clip", "ceiling_millidb", "release_ms"])
        );
        assert_eq!(
            set["properties"]["release_ms"]["pattern"],
            "^(?:[1-9][0-9]{0,2}|1000)$"
        );
        let clear = &conditions[old_conditions.len() + 1]["then"];
        assert_eq!(clear["additionalProperties"], false);
        assert_eq!(clear["required"], json!(["edit", "clip"]));
        assert_eq!(
            schema["properties"]["release_ms"]["pattern"],
            "^(?:[1-9][0-9]{0,2}|[1-4][0-9]{3}|5000)$"
        );
    }
}
