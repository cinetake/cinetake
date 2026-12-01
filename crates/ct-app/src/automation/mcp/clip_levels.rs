//! Existing loudness/peak targets only, with no analysis command or defaults.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let target = json!({"type":"string","pattern":"^-(?:[6-9][0-9]{3}|[12][0-9]{4}|3[0-5][0-9]{3}|36000)$","maxLength":6});
    let peak = json!({"type":"string","pattern":"^(?:0|-(?:[1-9][0-9]{0,3}|1[0-9]{4}|2[0-3][0-9]{3}|24000))$","maxLength":6});
    edit["properties"]["target_millilufs"] = target.clone();
    edit["properties"]["peak_millidb"] = peak.clone();
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    for (tag, field, schema) in [
        ("set_clip_leveling", "target_millilufs", target),
        ("set_clip_normalize", "peak_millidb", peak),
    ] {
        let mut properties = json!({"edit":{"const":tag},"clip":super::unsigned_schema()});
        properties[field] = schema;
        conditions.push(json!({"if":{"properties":{"edit":{"const":tag}},"required":["edit"]},"then":{"required":["edit","clip",field],"properties":properties,"additionalProperties":false}}));
    }
    for tag in ["clear_clip_leveling", "clear_clip_normalize"] {
        conditions.push(json!({"if":{"properties":{"edit":{"const":tag}},"required":["edit"]},"then":{"required":["edit","clip"],"properties":{"edit":{"const":tag},"clip":super::unsigned_schema()},"additionalProperties":false}}));
    }
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows add optional audio_levels with BOTH required leveling and normalize summaries. Each is none, finite with required canonical finite f32 string value, or invalid for that independently nonfinite slot. Leveling value is saved target LUFS; normalize value is saved peak dBFS, not measured/result loudness or gain. New rows include both; older missing is unavailable. Legacy simultaneous slots, finite out-of-UI-range values and -0 remain raw without normalization or source/parameter/permission claims. set_clip_leveling requires clip and canonical signed target_millilufs-36000..-6000; it sets only Leveling and clears Normalize like the existing UI. set_clip_normalize requires clip and canonical signed peak_millidb-24000..0; it sets only Normalize and clears Leveling. Each converts f32(integer)/1000 after bounds; no clamp/default/analysis command/progress. clear_clip_leveling and clear_clip_normalize require only clip and remove only their named field. Normal core source/unique-target/locks/owner/ref/Busy/live/pending/E22 correction/nonroot fixed-point/atomic one Undo/retry rules stay. Other audio/source/time data and existing model/DSP/renderer are unchanged; no source acquisition, model/native/file/device/output authority or async analysis API is added."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn levels_schema_closes_four_commands_without_changing_existing_audio_bounds() {
        let mut schema = json!({"properties":{},"allOf":[]});
        super::super::track_ducking::extend(&mut schema);
        super::super::clip_limiter::extend(&mut schema);
        super::super::clip_compressor::extend(&mut schema);
        super::super::clip_noise_removal::extend(&mut schema);
        let old = schema.clone();
        extend(&mut schema);
        let conditions = schema["allOf"].as_array().unwrap();
        let before = old["allOf"].as_array().unwrap();
        assert_eq!(&conditions[..before.len()], before.as_slice());
        assert_eq!(conditions.len(), before.len() + 4);
        for (key, value) in old["properties"].as_object().unwrap() {
            assert_eq!(&schema["properties"][key], value);
        }
        for (offset, tag, field) in [
            (0, "set_clip_leveling", "target_millilufs"),
            (1, "set_clip_normalize", "peak_millidb"),
        ] {
            let rule = &conditions[before.len() + offset];
            assert_eq!(rule["if"]["properties"]["edit"]["const"], tag);
            assert_eq!(rule["then"]["required"], json!(["edit", "clip", field]));
            assert_eq!(rule["then"]["additionalProperties"], false);
        }
        for (offset, tag) in [(2, "clear_clip_leveling"), (3, "clear_clip_normalize")] {
            let rule = &conditions[before.len() + offset];
            assert_eq!(rule["if"]["properties"]["edit"]["const"], tag);
            assert_eq!(rule["then"]["required"], json!(["edit", "clip"]));
            assert_eq!(rule["then"]["additionalProperties"], false);
        }
    }
}
