//! Built-in ColorAdjust uses five new properties, separate from custom shaders.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let channel = json!({"type":"string","pattern":"^(?:0|-?[1-9][0-9]{0,2}|-?1000)$","maxLength":5,
        "description":"Required canonical signed integer -1000..1000; saved through ordinary f32(integer)/1000. No numeric JSON, defaults or clamp."});
    let gamma = json!({"type":"string","pattern":"^(?:[2-9][0-9]{2}|[12][0-9]{3}|3000)$","maxLength":4,
        "description":"Required canonical unsigned integer200..3000; saved gamma uses ordinary f32(integer)/1000. No default or clamp."});
    for name in [
        "brightness_milli",
        "contrast_milli",
        "saturation_milli",
        "temperature_milli",
    ] {
        edit["properties"][name] = channel.clone();
    }
    edit["properties"]["gamma_milli"] = gamma.clone();
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({"if":{"properties":{"edit":{"const":"set_clip_color_adjust"}},"required":["edit"]},"then":{
        "required":["edit","clip","brightness_milli","contrast_milli","saturation_milli","temperature_milli","gamma_milli"],
        "properties":{"edit":{"const":"set_clip_color_adjust"},"clip":super::unsigned_schema(),"brightness_milli":channel.clone(),"contrast_milli":channel.clone(),"saturation_milli":channel.clone(),"temperature_milli":channel,"gamma_milli":gamma},
        "additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"clear_clip_color_adjust"}},"required":["edit"]},"then":{
        "required":["edit","clip"],"properties":{"edit":{"const":"clear_clip_color_adjust"},"clip":super::unsigned_schema()},"additionalProperties":false}}));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows add optional color_adjust for the built-in adjustment, separately from custom color_effect: none, finite with ALL required brightness/contrast/saturation/temperature/gamma canonical finite f32 strings, or invalid when any saved value is nonfinite. Older missing is unavailable. Raw finite legacy values, signed zero and out-of-UI-range values remain observations, not rendered/effective values, validation or permission. set_clip_color_adjust requires clip plus all five canonical decimal STRING values: brightness_milli, contrast_milli, saturation_milli and temperature_milli each-1000..1000, gamma_milli200..3000. All store ordinary f32(integer)/1000 with no defaults, partial update or clamp. clear_clip_color_adjust takes only clip and removes only the built-in slot. Some neutral adjustment remains distinct from None. Annotations and procedural backgrounds have no visual-effect style path and refuse; their own styles remain. The existing unique-picture/owner/ref/focus/locks/Busy/live/pending/E22/nonroot fixed-point/atomic one Undo/retry/changed notification guards remain; admitted equal or absent clear is a true no-op. Existing custom shader enable/parameter/remove, LUT/chroma/masks/styles/audio/timing/source and resource/file/device/output authority are unchanged. No shader/package/GPU job, model field or rendering policy is added."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_adjust_schema_requires_whole_slot_and_preserves_existing_custom_and_audio_bounds() {
        let mut schema = json!({"properties":{},"allOf":[]});
        super::super::clip_color_param::extend(&mut schema);
        super::super::clip_color_lifecycle::extend(&mut schema);
        super::super::track_ducking::extend(&mut schema);
        super::super::clip_limiter::extend(&mut schema);
        super::super::clip_compressor::extend(&mut schema);
        let old = schema.clone();
        extend(&mut schema);
        for (key, value) in old["properties"].as_object().unwrap() {
            assert_eq!(&schema["properties"][key], value);
        }
        let prior = old["allOf"].as_array().unwrap();
        let conditions = schema["allOf"].as_array().unwrap();
        assert_eq!(&conditions[..prior.len()], prior.as_slice());
        assert_eq!(conditions.len(), prior.len() + 2);
        let set = &conditions[prior.len()]["then"];
        assert_eq!(
            set["required"],
            json!([
                "edit",
                "clip",
                "brightness_milli",
                "contrast_milli",
                "saturation_milli",
                "temperature_milli",
                "gamma_milli"
            ])
        );
        assert_eq!(set["additionalProperties"], false);
        assert_eq!(set["properties"].as_object().unwrap().len(), 7);
        for field in [
            "brightness_milli",
            "contrast_milli",
            "saturation_milli",
            "temperature_milli",
            "gamma_milli",
        ] {
            assert_eq!(set["properties"][field]["type"], "string");
            assert!(set["properties"][field].get("default").is_none());
        }
        assert_eq!(
            set["properties"]["brightness_milli"]["pattern"],
            "^(?:0|-?[1-9][0-9]{0,2}|-?1000)$"
        );
        assert_eq!(
            set["properties"]["gamma_milli"]["pattern"],
            "^(?:[2-9][0-9]{2}|[12][0-9]{3}|3000)$"
        );
        let clear = &conditions[prior.len() + 1]["then"];
        assert_eq!(clear["required"], json!(["edit", "clip"]));
        assert_eq!(clear["additionalProperties"], false);
        assert_eq!(clear["properties"].as_object().unwrap().len(), 2);
    }
}
