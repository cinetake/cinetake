//! Existing annotation box geometry; widen only shared globals, never old locals.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let dimension = json!({"type":"string","pattern":"^(?:[4-9][0-9]{3}|[1-9][0-9]{4,6}|1[0-5][0-9]{6}|16[0-2][0-9]{5}|163[0-7][0-9]{4}|1638[0-3][0-9]{3}|16384000)$","maxLength":8});
    let width_union = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,6}|1[0-5][0-9]{6}|16[0-2][0-9]{5}|163[0-7][0-9]{4}|1638[0-3][0-9]{3}|16384000)$","maxLength":8});
    let radius = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,5}|1000000)$","maxLength":7});
    edit["properties"]["width_millipixels"] = width_union;
    edit["properties"]["height_millipixels"] = dimension.clone();
    edit["properties"]["radius_millipixels"] = radius.clone();
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({"if":{"properties":{"edit":{"const":"set_annotation_size"}},"required":["edit"]},"then":{
        "required":["edit","clip","width_millipixels","height_millipixels"],"properties":{"edit":{"const":"set_annotation_size"},"clip":super::unsigned_schema(),"width_millipixels":dimension.clone(),"height_millipixels":dimension},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"set_annotation_corner_radius"}},"required":["edit"]},"then":{
        "required":["edit","clip","radius_millipixels"],"properties":{"edit":{"const":"set_annotation_corner_radius"},"clip":super::unsigned_schema(),"radius_millipixels":radius},"additionalProperties":false}}));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows add optional annotation_geometry: none for nonannotation, otherwise stored with BOTH required size (exactly2nullable canonical finite-f32 STRINGs) and corner_radius (required nullable finite-f32 STRING). Each null independently means that saved scalar is nonfinite without hiding the others; finite -0/out-of-UI values stay raw. Older missing is unavailable. These are saved annotation box dimensions, not video/window/source dimensions, clip transform scale, effective camera/world geometry or source/shape admission. set_annotation_size requires clip plus width_millipixels and height_millipixels, canonical unsigned STRINGs4000..16384000 (4..16384pixels), for any existing Annotation including effects/audio. set_annotation_corner_radius requires clip plus radius_millipixels STRING0..1000000, only existing RoundedRectangle/SpeechBubble annotations. No shape/type creation/conversion, defaults/clamp/partial dimensions. Values use ordinary f32(integer)/1000 quantization. Size changes only annotation.size; radius changes only its saved corner-radius member. Freehand/keys/text/paint/other styles/clip transform/source/time remain. Existing owner/ref/focus/locks/Busy/live/pending/E22/nonroot fixed-point/atomic rollback/one Undo/retry/noop/notification rules remain. Shared width global grows to0..16384000 and radius to0..1000000 ONLY as unions; existing CLOSED Border/Stroke/Mask/Corners/Glow/Freeze branches retain their own exact bounds. No paths/source acquisition, renderer/model/schema/settings or file/device/output authority is introduced."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annotation_geometry_schema_widens_globals_but_keeps_all_old_local_limits_exact() {
        let mut schema = json!({"properties":{},"allOf":[]});
        super::super::clip_chroma_key::extend(&mut schema);
        super::super::clip_picture_frame::extend(&mut schema);
        super::super::clip_shadow_glow::extend(&mut schema);
        super::super::clip_mask::extend(&mut schema);
        super::super::clip_freeze_region::extend(&mut schema);
        super::super::annotation_paint::extend(&mut schema);
        super::super::annotation_style::extend(&mut schema);
        let old = schema.clone();
        extend(&mut schema);
        for (key, value) in old["properties"].as_object().unwrap() {
            if key != "width_millipixels" && key != "radius_millipixels" {
                assert_eq!(&schema["properties"][key], value);
            }
        }
        let prior = old["allOf"].as_array().unwrap();
        let conditions = schema["allOf"].as_array().unwrap();
        assert_eq!(&conditions[..prior.len()], prior.as_slice());
        assert_eq!(conditions.len(), prior.len() + 2);
        for tag in [
            "set_clip_border",
            "set_annotation_stroke",
            "set_clip_corners",
            "set_clip_glow",
            "set_clip_mask",
            "set_clip_freeze_region",
        ] {
            let index = prior
                .iter()
                .position(|rule| rule["if"]["properties"]["edit"]["const"] == tag)
                .unwrap();
            assert_eq!(conditions[index], prior[index]);
        }
        assert_ne!(
            schema["properties"]["width_millipixels"],
            old["properties"]["width_millipixels"]
        );
        assert_eq!(
            schema["properties"]["radius_millipixels"]["pattern"],
            "^(?:0|[1-9][0-9]{0,5}|1000000)$"
        );
        let size = &conditions[prior.len()]["then"];
        assert_eq!(
            size["required"],
            json!(["edit", "clip", "width_millipixels", "height_millipixels"])
        );
        assert_eq!(size["properties"].as_object().unwrap().len(), 4);
        assert_eq!(size["additionalProperties"], false);
        assert_eq!(
            size["properties"]["width_millipixels"],
            size["properties"]["height_millipixels"]
        );
        assert_ne!(
            size["properties"]["width_millipixels"],
            schema["properties"]["width_millipixels"]
        );
        assert_eq!(
            size["properties"]["height_millipixels"],
            schema["properties"]["height_millipixels"]
        );
        let radius = &conditions[prior.len() + 1]["then"];
        assert_eq!(
            radius["required"],
            json!(["edit", "clip", "radius_millipixels"])
        );
        assert_eq!(radius["properties"].as_object().unwrap().len(), 3);
        assert_eq!(radius["additionalProperties"], false);
        assert_eq!(
            radius["properties"]["radius_millipixels"],
            schema["properties"]["radius_millipixels"]
        );
    }
}
