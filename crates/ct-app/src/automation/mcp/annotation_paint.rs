//! Shape fill and shape/line stroke, retaining old RGB/RGBA and width domains.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let fill = json!({"anyOf":[{"type":"null"},super::rgba_schema()]});
    let width = json!({"type":"string","pattern":"^(?:[5-9][0-9]{2}|[1-9][0-9]{3,4}|100000)$","maxLength":6});
    edit["properties"]["fill"] = fill.clone();
    edit["properties"]["dashed"] = json!({"type":"boolean"});
    // Border's global0..100000 width and RGB/RGBA color union stay unchanged.
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({"if":{"properties":{"edit":{"const":"set_annotation_fill"}},"required":["edit"]},"then":{
        "required":["edit","clip","fill"],"properties":{"edit":{"const":"set_annotation_fill"},"clip":super::unsigned_schema(),"fill":fill},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"set_annotation_stroke"}},"required":["edit"]},"then":{
        "required":["edit","clip","color","width_millipixels","dashed"],"properties":{"edit":{"const":"set_annotation_stroke"},"clip":super::unsigned_schema(),"color":super::rgba_schema(),"width_millipixels":width,"dashed":{"type":"boolean"}},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"clear_annotation_stroke"}},"required":["edit"]},"then":{
        "required":["edit","clip"],"properties":{"edit":{"const":"clear_annotation_stroke"},"clip":super::unsigned_schema()},"additionalProperties":false}}));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows add optional annotation_paint: none for a nonannotation source, otherwise stored with BOTH required fill and stroke. Fill is explicit null or exactly4integerRGBAbytes; transparent RGBA stays present. Stroke is none or stored with ALL required colorRGBA4,width (canonical finite-f32 STRING or explicit null for nonfinite width),dashed Boolean. Missing nullable width is invalid; other fields remain when width is null. Finite legacy -0/out-of-UI width stays raw without render/shape/admission inference. Older missing summary is unavailable. set_annotation_fill requires clip and explicit fill:null orRGBA4; only an existing Shape annotation fill changes, never type/text/shape creation. set_annotation_stroke requires complete clip,colorRGBA4,width_millipixels (canonical unsigned STRING500..100000, ordinary f32(integer)/1000),dashed actual Boolean; only existing Shape or Line annotation stroke changes. clear_annotation_stroke takes only clip and clears only that stroke. Effects/audio annotations refuse these edits; no defaults, clamp, missing-null substitution or partial update. Global colorRGB/RGBA union, Border0..100000 width and all old CLOSED local branches remain exact. Admitted exact equality or absent clear creates no history/notification/cancellation; normal unique current target/owner/ref/focus/locks/Busy/live/pending/E22/nonroot fixed-point/atomic rollback/one Undo/retry/changed notifications remain. Existing text/outline/geometry/corners/shadow/other styles/source/time remain; no paths/font lookup, source/resource/file/device/output authority or renderer/model/schema/settings change."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annotation_paint_schema_keeps_global_border_width_and_color_union_exact() {
        let mut schema = json!({"properties":{},"allOf":[]});
        super::super::clip_chroma_key::extend(&mut schema);
        super::super::clip_picture_frame::extend(&mut schema);
        super::super::clip_shadow_glow::extend(&mut schema);
        let old = schema.clone();
        extend(&mut schema);
        for (key, value) in old["properties"].as_object().unwrap() {
            assert_eq!(&schema["properties"][key], value);
        }
        let prior = old["allOf"].as_array().unwrap();
        let conditions = schema["allOf"].as_array().unwrap();
        assert_eq!(&conditions[..prior.len()], prior.as_slice());
        assert_eq!(conditions.len(), prior.len() + 3);
        let fill = &conditions[prior.len()]["then"];
        assert_eq!(fill["required"], json!(["edit", "clip", "fill"]));
        assert_eq!(fill["additionalProperties"], false);
        assert_eq!(
            fill["properties"]["fill"],
            json!({"anyOf":[{"type":"null"},super::super::rgba_schema()]})
        );
        let stroke = &conditions[prior.len() + 1]["then"];
        assert_eq!(
            stroke["required"],
            json!(["edit", "clip", "color", "width_millipixels", "dashed"])
        );
        assert_eq!(stroke["properties"].as_object().unwrap().len(), 5);
        assert_eq!(stroke["additionalProperties"], false);
        assert_eq!(stroke["properties"]["color"], super::super::rgba_schema());
        assert_eq!(
            stroke["properties"]["width_millipixels"]["pattern"],
            "^(?:[5-9][0-9]{2}|[1-9][0-9]{3,4}|100000)$"
        );
        assert_ne!(
            stroke["properties"]["width_millipixels"],
            schema["properties"]["width_millipixels"]
        );
        assert_eq!(
            schema["properties"]["width_millipixels"]["pattern"],
            "^(?:0|[1-9][0-9]{0,4}|100000)$"
        );
        assert_eq!(stroke["properties"]["dashed"], json!({"type":"boolean"}));
        let clear = &conditions[prior.len() + 2]["then"];
        assert_eq!(clear["required"], json!(["edit", "clip"]));
        assert_eq!(clear["properties"].as_object().unwrap().len(), 2);
        assert_eq!(clear["additionalProperties"], false);
        assert_eq!(
            schema["properties"].as_object().unwrap().len(),
            old["properties"].as_object().unwrap().len() + 2
        );
    }
}
