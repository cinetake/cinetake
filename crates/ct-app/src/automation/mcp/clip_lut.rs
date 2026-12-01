//! Strength/removal of an already assigned LUT, without a resource input.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let strength =
        json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,5}|1000000)$","maxLength":7});
    edit["properties"]["strength_ppm"] = strength.clone();
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({"if":{"properties":{"edit":{"const":"set_clip_lut_strength"}},"required":["edit"]},"then":{
        "required":["edit","clip","strength_ppm"],"properties":{"edit":{"const":"set_clip_lut_strength"},"clip":super::unsigned_schema(),"strength_ppm":strength},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"clear_clip_lut"}},"required":["edit"]},"then":{
        "required":["edit","clip"],"properties":{"edit":{"const":"clear_clip_lut"},"clip":super::unsigned_schema()},"additionalProperties":false}}));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows add optional lut: none, finite with required strength (raw canonical finite-f32 STRING), or invalid if saved strength is nonfinite. Older missing is unavailable. Finite saved -0/out-of-UI strength stays raw metadata; there is deliberately no LUT path/name, file validation, discovery, readiness or resource permission inference. set_clip_lut_strength requires clip and strength_ppm, a canonical unsigned decimal STRING0..1000000; ordinary f32(integer)/1000000 quantization, no clamp/default/float or attach action. A LUT must already be assigned; only its strength changes and its path remains exactly unchanged. clear_clip_lut takes only clip and clears only that slot. No path input, file I/O/probe/load, LUT attach/discovery/read grant, shader/model/renderer or settings change. Existing rendered-style source eligibility/unique current target/owner/ref/focus/locks/Busy/live/pending/E22/nonroot fixed-point/atomic rollback/one Undo/retry/changed-notification rules apply. Equal admitted resulting strength preserves raw bits/history/async authority; an admitted absent Clear is a true no-op. Other styles, audio, source bindings/clocks and output/device/file authority remain unchanged."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lut_schema_is_closed_and_preserves_all_existing_effect_properties() {
        let mut schema = json!({"properties":{},"allOf":[]});
        super::super::clip_color_adjust::extend(&mut schema);
        super::super::clip_transitions::extend(&mut schema);
        super::super::clip_crop::extend(&mut schema);
        super::super::clip_chroma_key::extend(&mut schema);
        super::super::clip_picture_frame::extend(&mut schema);
        super::super::clip_shadow_glow::extend(&mut schema);
        super::super::clip_device_frame::extend(&mut schema);
        super::super::clip_mask::extend(&mut schema);
        super::super::clip_motion_blur::extend(&mut schema);
        let old = schema.clone();
        assert!(old["properties"].get("strength_ppm").is_none());
        extend(&mut schema);
        for (key, value) in old["properties"].as_object().unwrap() {
            assert_eq!(&schema["properties"][key], value);
        }
        assert_eq!(
            schema["properties"].as_object().unwrap().len(),
            old["properties"].as_object().unwrap().len() + 1
        );
        let prior = old["allOf"].as_array().unwrap();
        let conditions = schema["allOf"].as_array().unwrap();
        assert_eq!(&conditions[..prior.len()], prior.as_slice());
        assert_eq!(conditions.len(), prior.len() + 2);
        let set = &conditions[prior.len()]["then"];
        assert_eq!(set["required"], json!(["edit", "clip", "strength_ppm"]));
        assert_eq!(set["properties"].as_object().unwrap().len(), 3);
        assert_eq!(set["additionalProperties"], false);
        assert_eq!(
            set["properties"]["strength_ppm"],
            schema["properties"]["strength_ppm"]
        );
        assert_eq!(
            set["properties"]["strength_ppm"]["pattern"],
            "^(?:0|[1-9][0-9]{0,5}|1000000)$"
        );
        assert_eq!(set["properties"]["strength_ppm"]["maxLength"], 7);
        assert!(set["properties"]["strength_ppm"].get("default").is_none());
        assert!(schema["properties"].get("path").is_none());
        let clear = &conditions[prior.len() + 1]["then"];
        assert_eq!(clear["required"], json!(["edit", "clip"]));
        assert_eq!(clear["properties"].as_object().unwrap().len(), 2);
        assert_eq!(clear["additionalProperties"], false);
        let mut tool =
            json!({"inputSchema":{"properties":{"command":{"description":"retained help"}}}});
        describe(&mut tool);
        assert!(
            tool["inputSchema"]["properties"]["command"]["description"]
                .as_str()
                .unwrap()
                .starts_with("retained help ")
        );
    }
}
