//! Existing mask; shared left/top union is wider, local Crop stays unchanged.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let position = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,5}|1[0-9]{6}|2000000|-(?:[1-9][0-9]{0,5}|1000000))$","maxLength":8});
    let size = json!({"type":"string","pattern":"^(?:[1-9][0-9]{4,5}|[12][0-9]{6}|3000000)$","maxLength":7});
    let radius = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,4}|[1-3][0-9]{5}|400000)$","maxLength":6});
    let feather =
        json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,4}|1[0-9]{5}|200000)$","maxLength":6});
    // The complete old Crop condition retains its own unsigned0..950000 copies.
    edit["properties"]["left_ppm"] = position.clone();
    edit["properties"]["top_ppm"] = position.clone();
    edit["properties"]["width_ppm"] = size.clone();
    edit["properties"]["height_ppm"] = size.clone();
    if edit["properties"].get("radius_millipixels").is_none() {
        edit["properties"]["radius_millipixels"] = radius.clone();
    }
    edit["properties"]["feather_millipixels"] = feather.clone();
    let shape = json!({"type":"string","enum":["rectangle","ellipse"]});
    edit["properties"]["shape"] = shape.clone();
    edit["properties"]["invert"] = json!({"type":"boolean"});
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({"if":{"properties":{"edit":{"const":"set_clip_mask"}},"required":["edit"]},"then":{
        "required":["edit","clip","shape","left_ppm","top_ppm","width_ppm","height_ppm","radius_millipixels","feather_millipixels","invert"],"properties":{"edit":{"const":"set_clip_mask"},"clip":super::unsigned_schema(),"shape":shape,"left_ppm":position.clone(),"top_ppm":position,"width_ppm":size.clone(),"height_ppm":size,"radius_millipixels":radius,"feather_millipixels":feather,"invert":{"type":"boolean"}},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"clear_clip_mask"}},"required":["edit"]},"then":{
        "required":["edit","clip"],"properties":{"edit":{"const":"clear_clip_mask"},"clip":super::unsigned_schema()},"additionalProperties":false}}));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows add optional mask: none, finite with ALL required shape rectangle/ellipse, raw left/top/width/height/radius/feather canonical finite f32 strings and actual Boolean invert, or invalid if any scalar is nonfinite. Older missing is unavailable. Legacy finite out-of-UI geometry/-0 stays raw, without source/render/geometry-validity or permission inference. set_clip_mask requires clip and the complete shape,left_ppm,top_ppm,width_ppm,height_ppm,radius_millipixels,feather_millipixels,invert configuration. Shape is an exact string, not object alias; invert is an actual Boolean. Signed canonical left/top STRINGs-1000000..2000000, unsigned width/height10000..3000000, radius0..400000 and feather0..200000. PPM fields store f32(integer)/1000000 uncropped-picture fractions; radius/feather use f32(integer)/1000 canvas pixels. No defaults, partial update, normalization or clamp. clear_clip_mask takes only clip and removes only this slot. Shared global left/top widen to the mask domain; Crop CLOSED local unsigned0..950000 edge/sum guards and global right/bottom remain unchanged. Existing global radius400000/color union and localstyle bounds remain. Rendered-style eligibility excludes Annotation/Background even equal/Clear; normal unique-target/owner/ref/focus/locks/Busy/live/pending/E22/nonroot fixed-point/atomic one Undo/retry/noop rules apply. No other style/audio/source/time, renderer/model/resource/file/device/output authority or settings change."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_global_position_union_preserves_closed_crop_and_other_style_bounds() {
        let mut schema = json!({"properties":{},"allOf":[]});
        super::super::clip_crop::extend(&mut schema);
        super::super::clip_chroma_key::extend(&mut schema);
        super::super::clip_picture_frame::extend(&mut schema);
        super::super::clip_shadow_glow::extend(&mut schema);
        super::super::clip_device_frame::extend(&mut schema);
        let old = schema.clone();
        extend(&mut schema);
        for (key, value) in old["properties"].as_object().unwrap() {
            if key != "left_ppm" && key != "top_ppm" {
                assert_eq!(&schema["properties"][key], value);
            }
        }
        let prior = old["allOf"].as_array().unwrap();
        let conditions = schema["allOf"].as_array().unwrap();
        assert_eq!(&conditions[..prior.len()], prior.as_slice());
        assert_eq!(conditions.len(), prior.len() + 2);
        let crop = &conditions[0]["then"];
        assert_eq!(
            crop["properties"]["left_ppm"],
            old["properties"]["left_ppm"]
        );
        assert_eq!(crop["properties"]["top_ppm"], old["properties"]["top_ppm"]);
        assert_eq!(crop["additionalProperties"], false);
        assert_eq!(
            schema["properties"]["left_ppm"],
            schema["properties"]["top_ppm"]
        );
        assert_ne!(
            schema["properties"]["left_ppm"],
            old["properties"]["left_ppm"]
        );
        let set = &conditions[prior.len()]["then"];
        assert_eq!(
            set["required"],
            json!([
                "edit",
                "clip",
                "shape",
                "left_ppm",
                "top_ppm",
                "width_ppm",
                "height_ppm",
                "radius_millipixels",
                "feather_millipixels",
                "invert"
            ])
        );
        assert_eq!(set["additionalProperties"], false);
        assert_eq!(set["properties"].as_object().unwrap().len(), 10);
        assert_eq!(
            set["properties"]["shape"],
            json!({"type":"string","enum":["rectangle","ellipse"]})
        );
        assert_eq!(set["properties"]["invert"], json!({"type":"boolean"}));
        assert_eq!(
            set["properties"]["left_ppm"]["pattern"],
            "^(?:0|[1-9][0-9]{0,5}|1[0-9]{6}|2000000|-(?:[1-9][0-9]{0,5}|1000000))$"
        );
        assert_eq!(
            set["properties"]["width_ppm"]["pattern"],
            "^(?:[1-9][0-9]{4,5}|[12][0-9]{6}|3000000)$"
        );
        assert_eq!(
            conditions[prior.len() + 1]["then"]["required"],
            json!(["edit", "clip"])
        );
        assert_eq!(
            conditions[prior.len() + 1]["then"]["additionalProperties"],
            false
        );
    }
}
