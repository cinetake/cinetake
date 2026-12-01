//! Complete video-source freeze region with command-local geometry constraints.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let position = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,4}|[1-8][0-9]{5}|9[0-8][0-9]{4}|990000)$","maxLength":6});
    let size = json!({"type":"string","pattern":"^(?:[1-9][0-9]{4,5}|1000000)$","maxLength":7});
    let radius = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,4}|[1-3][0-9]{5}|400000)$","maxLength":6});
    let feather =
        json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,4}|1[0-9]{5}|200000)$","maxLength":6});
    let shape = json!({"type":"string","enum":["rectangle","ellipse"]});
    let frame = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,18})$","maxLength":19,"description":"Canonical nonnegative signed-i64 media-source ticks0..9223372036854775807, not a frame number or focused timeline time. Typed service enforces integer and current saved-source extent bounds."});
    // Existing global Crop/Mask unions already contain these narrower domains.
    // Retain every old property and CLOSED command condition byte-for-byte.
    edit["properties"]["frame"] = frame.clone();
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({"if":{"properties":{"edit":{"const":"set_clip_freeze_region"}},"required":["edit"]},"then":{
        "required":["edit","clip","shape","left_ppm","top_ppm","width_ppm","height_ppm","radius_millipixels","feather_millipixels","frame"],"properties":{"edit":{"const":"set_clip_freeze_region"},"clip":super::unsigned_schema(),"shape":shape,"left_ppm":position.clone(),"top_ppm":position,"width_ppm":size.clone(),"height_ppm":size,"radius_millipixels":radius,"feather_millipixels":feather,"frame":frame},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"clear_clip_freeze_region"}},"required":["edit"]},"then":{
        "required":["edit","clip"],"properties":{"edit":{"const":"clear_clip_freeze_region"},"clip":super::unsigned_schema()},"additionalProperties":false}}));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows add optional freeze_region: none, finite with ALL required shape rectangle/ellipse, rect array of four raw canonical finite-f32 STRINGs in left/top/width/height order, radius/feather finite-f32 STRINGs and signed-i64 frame tick STRING, or invalid only for nonfinite saved floats. Older missing is unavailable. Negative legacy frame, finite out-of-domain geometry and -0 remain raw metadata, not source-frame availability, model/source admission or geometry validity. No paths. set_clip_freeze_region requires the complete clip/shape/left_ppm/top_ppm/width_ppm/height_ppm/radius_millipixels/feather_millipixels/frame tuple. Unsigned canonical integer STRING left/top0..990000, width/height10000..1000000 with left+width and top+height each<=1000000, radius0..400000 and feather0..200000. Geometry uses ordinary f32(integer)/1000000 fractions or /1000 canvas pixels without clamp; sums are checked before conversion. Frame is a canonical nonnegative signed-i64 media-source tick STRING, not a frame ordinal or composition time; existing source admission/metadata extent also guards it. Shape is an exact string, no default/alias. clear_clip_freeze_region takes only clip and clears only that slot. Current video-source eligibility, strong owner/ref/focus/locks/Busy/live/pending/E22/nonroot fixed-point/atomic rollback/one Undo/retry/noop/changed-notification rules remain. Existing global Crop/Mask unions and CLOSED local rules remain exact. Other clip/source/style/audio/time values, render order and decoder policy stay; no paths, source modification, media acquisition, extra file/device/output grant or model/schema/settings change."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn freeze_region_schema_preserves_crop_mask_unions_and_closes_its_own_geometry() {
        let mut schema = json!({"properties":{},"allOf":[]});
        super::super::clip_crop::extend(&mut schema);
        super::super::clip_chroma_key::extend(&mut schema);
        super::super::clip_picture_frame::extend(&mut schema);
        super::super::clip_shadow_glow::extend(&mut schema);
        super::super::clip_mask::extend(&mut schema);
        super::super::clip_motion_blur::extend(&mut schema);
        let old = schema.clone();
        assert!(old["properties"].get("frame").is_none());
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
                "frame"
            ])
        );
        assert_eq!(set["properties"].as_object().unwrap().len(), 10);
        assert_eq!(set["additionalProperties"], false);
        assert_eq!(set["properties"]["left_ppm"], set["properties"]["top_ppm"]);
        assert_ne!(
            set["properties"]["left_ppm"],
            schema["properties"]["left_ppm"]
        );
        assert_eq!(
            set["properties"]["left_ppm"]["pattern"],
            "^(?:0|[1-9][0-9]{0,4}|[1-8][0-9]{5}|9[0-8][0-9]{4}|990000)$"
        );
        assert_eq!(
            set["properties"]["width_ppm"]["pattern"],
            "^(?:[1-9][0-9]{4,5}|1000000)$"
        );
        assert_eq!(
            set["properties"]["shape"],
            json!({"type":"string","enum":["rectangle","ellipse"]})
        );
        assert_eq!(set["properties"]["frame"], schema["properties"]["frame"]);
        assert_eq!(set["properties"]["frame"]["maxLength"], 19);
        assert!(set["properties"].get("invert").is_none());
        let clear = &conditions[prior.len() + 1]["then"];
        assert_eq!(clear["required"], json!(["edit", "clip"]));
        assert_eq!(clear["properties"].as_object().unwrap().len(), 2);
        assert_eq!(clear["additionalProperties"], false);
    }
}
