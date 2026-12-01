//! Existing annotation UI distance; old ClipShadow blur and color unions stay.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let distance = json!({"type":"string","pattern":"^(?:0|-?(?:[1-9][0-9]{0,4}|1[0-9]{5}|200000))$","maxLength":7});
    let blur = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,4}|100000)$","maxLength":6});
    edit["properties"]["distance_millipixels"] = distance.clone();
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({"if":{"properties":{"edit":{"const":"set_annotation_shadow"}},"required":["edit"]},"then":{
        "required":["edit","clip","color","distance_millipixels","blur_millipixels"],"properties":{"edit":{"const":"set_annotation_shadow"},"clip":super::unsigned_schema(),"color":super::rgba_schema(),"distance_millipixels":distance,"blur_millipixels":blur},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"clear_annotation_shadow"}},"required":["edit"]},"then":{
        "required":["edit","clip"],"properties":{"edit":{"const":"clear_annotation_shadow"},"clip":super::unsigned_schema()},"additionalProperties":false}}));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows add optional annotation_shadow: none for nonannotation, otherwise stored with required shadow. That shadow is none or stored with ALL required colorRGBA4,offset exactly2nullable canonical finite-f32 STRINGs,blur required nullable finite-f32 STRING. Each null independently reports nonfinite saved scalar without hiding color/other values; finite -0/out-of-UI values stay raw. Older missing is unavailable, not inferred default. Metadata includes any Annotation without claiming edit eligibility or effective layout. set_annotation_shadow requires complete clip,colorRGBA4,distance_millipixels (canonical signed STRING-200000..200000),blur_millipixels (canonical unsigned STRING0..100000); only existing Shape or Line annotations qualify. Ordinary existing UI math sets y=f32(distance)/1000 and x=y*0.66, blur=f32(integer)/1000, with no clamp/default/partial update. clear_annotation_shadow takes only clip and removes only this annotation shadow; admitted absence is a true no-op. Exact admitted equality preserves bits/history/async authority. Existing owner/ref/focus/locks/Busy/live/pending/E22/nonroot fixed-point/atomic rollback/one Undo/retry/changed notifications remain. Old global ClipShadow blur0..150000 and RGB/RGBA color unions and all prior closed branches stay exact; only the new annotation local blur range is0..100000. Other text/paint/style/geometry/clip shadow/source/time remain, without resource/path/file/device/output grants or renderer/model/schema/settings changes."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annotation_shadow_schema_keeps_clip_shadow_blur_and_old_color_union_exact() {
        let mut schema = json!({"properties":{},"allOf":[]});
        super::super::clip_chroma_key::extend(&mut schema);
        super::super::clip_picture_frame::extend(&mut schema);
        super::super::clip_shadow_glow::extend(&mut schema);
        super::super::annotation_paint::extend(&mut schema);
        super::super::annotation_geometry::extend(&mut schema);
        let old = schema.clone();
        extend(&mut schema);
        for (key, value) in old["properties"].as_object().unwrap() {
            assert_eq!(&schema["properties"][key], value);
        }
        let prior = old["allOf"].as_array().unwrap();
        let conditions = schema["allOf"].as_array().unwrap();
        assert_eq!(&conditions[..prior.len()], prior.as_slice());
        assert_eq!(conditions.len(), prior.len() + 2);
        assert_eq!(
            schema["properties"]["blur_millipixels"]["pattern"],
            "^(?:0|[1-9][0-9]{0,4}|1[0-4][0-9]{4}|150000)$"
        );
        let set = &conditions[prior.len()]["then"];
        assert_eq!(
            set["required"],
            json!([
                "edit",
                "clip",
                "color",
                "distance_millipixels",
                "blur_millipixels"
            ])
        );
        assert_eq!(set["properties"].as_object().unwrap().len(), 5);
        assert_eq!(set["additionalProperties"], false);
        assert_eq!(set["properties"]["color"], super::super::rgba_schema());
        assert_eq!(
            set["properties"]["distance_millipixels"],
            schema["properties"]["distance_millipixels"]
        );
        assert_eq!(
            set["properties"]["distance_millipixels"]["pattern"],
            "^(?:0|-?(?:[1-9][0-9]{0,4}|1[0-9]{5}|200000))$"
        );
        assert_eq!(
            set["properties"]["blur_millipixels"]["pattern"],
            "^(?:0|[1-9][0-9]{0,4}|100000)$"
        );
        assert_ne!(
            set["properties"]["blur_millipixels"],
            schema["properties"]["blur_millipixels"]
        );
        let clear = &conditions[prior.len() + 1]["then"];
        assert_eq!(clear["required"], json!(["edit", "clip"]));
        assert_eq!(clear["properties"].as_object().unwrap().len(), 2);
        assert_eq!(clear["additionalProperties"], false);
        assert_eq!(
            schema["properties"].as_object().unwrap().len(),
            old["properties"].as_object().unwrap().len() + 1
        );
    }
}
