//! Existing shadow/glow slots; preserve global unions and exact local bounds.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let rgba = super::rgba_schema();
    // Existing PictureFrame already owns these wider shared shapes. Standalone
    // schema construction gets the same unions, never a narrower Glow radius.
    if edit["properties"].get("color").is_none() {
        let rgb = json!({"type":"array","minItems":3,"maxItems":3,"items":{"type":"integer","minimum":0,"maximum":255}});
        edit["properties"]["color"] = json!({"anyOf":[rgb,rgba.clone()]});
    }
    if edit["properties"].get("radius_millipixels").is_none() {
        edit["properties"]["radius_millipixels"] = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,4}|[1-3][0-9]{5}|400000)$","maxLength":6});
    }
    let offset = json!({"type":"string","pattern":"^(?:0|-?(?:[1-9][0-9]{0,4}|[1-3][0-9]{5}|400000))$","maxLength":7});
    let radius = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,4}|1[0-4][0-9]{4}|150000)$","maxLength":6});
    let intensity = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,5}|1[0-9]{6}|2000000)$","maxLength":7});
    edit["properties"]["offset_x_millipixels"] = offset.clone();
    edit["properties"]["offset_y_millipixels"] = offset.clone();
    edit["properties"]["blur_millipixels"] = radius.clone();
    edit["properties"]["intensity_ppm"] = intensity.clone();
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({"if":{"properties":{"edit":{"const":"set_clip_shadow"}},"required":["edit"]},"then":{
        "required":["edit","clip","color","offset_x_millipixels","offset_y_millipixels","blur_millipixels"],"properties":{"edit":{"const":"set_clip_shadow"},"clip":super::unsigned_schema(),"color":rgba.clone(),"offset_x_millipixels":offset.clone(),"offset_y_millipixels":offset,"blur_millipixels":radius.clone()},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"clear_clip_shadow"}},"required":["edit"]},"then":{
        "required":["edit","clip"],"properties":{"edit":{"const":"clear_clip_shadow"},"clip":super::unsigned_schema()},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"set_clip_glow"}},"required":["edit"]},"then":{
        "required":["edit","clip","color","radius_millipixels","intensity_ppm"],"properties":{"edit":{"const":"set_clip_glow"},"clip":super::unsigned_schema(),"color":rgba,"radius_millipixels":radius,"intensity_ppm":intensity},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"clear_clip_glow"}},"required":["edit"]},"then":{
        "required":["edit","clip"],"properties":{"edit":{"const":"clear_clip_glow"},"clip":super::unsigned_schema()},"additionalProperties":false}}));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows add optional shadow_glow with BOTH required independent shadow/glow states: none; finite shadow with RGBA4 color and raw offset_x/offset_y/blur canonical finite f32 strings, finite glow with RGBA4 color and raw radius/intensity strings; or invalid per slot. Older missing is unavailable. Legacy finite out-of-UI values, signedzero and present alpha0 remain raw observations, not rendering/source/permission inference. set_clip_shadow requires clip, color exactly4 integerbytes0..255 and canonical signed offset_x_millipixels/offset_y_millipixels each-400000..400000 plus unsigned blur_millipixels0..150000. set_clip_glow requires clip, RGBA4 color, unsigned radius_millipixels0..150000 and intensity_ppm0..2000000. Size/offset values store f32(integer)/1000 canvas pixels; intensity stores f32(integer)/1000000. All fields explicit, no defaults/partial update/clamp. Clear variants require only clip and remove only the named slot. Present zero sizes/intensity/alpha remain distinct from None. Shared global color RGB3/RGBA4 and radius0..400000 remain for Chroma/Corners; exact closed local Shadow/Glow colors are RGBA4 and local Glow radius is0..150000. Existing rendered-style source eligibility excludes Annotation/Background even equal/Clear; raw read stays independent. All unique-target/owner/ref/focus/local+ancestor locks/Busy/live/pending/E22/nonroot fixed-point/atomic one Undo/retry/noop/notification rules remain. No other visual/audio/source/time fields, old bounds, renderer/model/resource/file/device/output authority or settings change."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadow_glow_local_bounds_leave_actual_chroma_corners_and_shared_unions_unchanged() {
        let mut schema = json!({"properties":{},"allOf":[]});
        super::super::clip_chroma_key::extend(&mut schema);
        super::super::clip_picture_frame::extend(&mut schema);
        super::super::clip_color_adjust::extend(&mut schema);
        super::super::clip_color_param::extend(&mut schema);
        super::super::clip_compressor::extend(&mut schema);
        let old = schema.clone();
        extend(&mut schema);
        for (key, value) in old["properties"].as_object().unwrap() {
            assert_eq!(&schema["properties"][key], value);
        }
        assert_eq!(
            schema["properties"]["radius_millipixels"]["pattern"],
            "^(?:0|[1-9][0-9]{0,4}|[1-3][0-9]{5}|400000)$"
        );
        assert_eq!(
            schema["properties"]["color"]["anyOf"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        let prior = old["allOf"].as_array().unwrap();
        let conditions = schema["allOf"].as_array().unwrap();
        assert_eq!(&conditions[..prior.len()], prior.as_slice());
        assert_eq!(conditions.len(), prior.len() + 4);
        let chroma = conditions
            .iter()
            .find(|item| item["if"]["properties"]["edit"]["const"] == "set_clip_chroma_key")
            .unwrap();
        assert_eq!(chroma["then"]["properties"]["color"]["minItems"], 3);
        let corners = conditions
            .iter()
            .find(|item| item["if"]["properties"]["edit"]["const"] == "set_clip_corners")
            .unwrap();
        assert_eq!(
            corners["then"]["properties"]["radius_millipixels"],
            old["properties"]["radius_millipixels"]
        );
        let shadow = &conditions[prior.len()]["then"];
        assert_eq!(
            shadow["required"],
            json!([
                "edit",
                "clip",
                "color",
                "offset_x_millipixels",
                "offset_y_millipixels",
                "blur_millipixels"
            ])
        );
        assert_eq!(shadow["additionalProperties"], false);
        assert_eq!(shadow["properties"]["color"], super::super::rgba_schema());
        let glow = &conditions[prior.len() + 2]["then"];
        assert_eq!(
            glow["required"],
            json!([
                "edit",
                "clip",
                "color",
                "radius_millipixels",
                "intensity_ppm"
            ])
        );
        assert_eq!(glow["additionalProperties"], false);
        assert_eq!(glow["properties"]["color"], super::super::rgba_schema());
        assert_eq!(
            glow["properties"]["radius_millipixels"]["pattern"],
            "^(?:0|[1-9][0-9]{0,4}|1[0-4][0-9]{4}|150000)$"
        );
        assert_eq!(
            glow["properties"]["intensity_ppm"]["pattern"],
            "^(?:0|[1-9][0-9]{0,5}|1[0-9]{6}|2000000)$"
        );
        for at in [prior.len() + 1, prior.len() + 3] {
            assert_eq!(conditions[at]["then"]["required"], json!(["edit", "clip"]));
            assert_eq!(conditions[at]["then"]["additionalProperties"], false);
        }
    }
}
