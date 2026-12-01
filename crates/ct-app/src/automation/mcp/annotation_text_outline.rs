//! Existing text outline controls; shape strokes retain their independent schema.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let width = json!({"type":"string","pattern":"^(?:[5-9][0-9]{2}|[1-9][0-9]{3,4}|100000)$","maxLength":6});
    let rules = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    rules.push(json!({"if":{"properties":{"edit":{"const":"set_annotation_text_outline"}},"required":["edit"]},"then":{
        "required":["edit","clip","color","width_millipixels"],"properties":{"edit":{"const":"set_annotation_text_outline"},"clip":super::unsigned_schema(),"color":super::rgba_schema(),"width_millipixels":width},"additionalProperties":false}}));
    rules.push(json!({"if":{"properties":{"edit":{"const":"clear_annotation_text_outline"}},"required":["edit"]},"then":{
        "required":["edit","clip"],"properties":{"edit":{"const":"clear_annotation_text_outline"},"clip":super::unsigned_schema()},"additionalProperties":false}}));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} set_annotation_text_outline requires clip, explicit four-byte straight RGBA color, and canonical width_millipixels STRING500..100000 (0.5..100pixels). It replaces only the TextBlock outline with a solid stroke (dashed=false), including a legacy dashed outline; clear_annotation_text_outline removes only that outline. An existing Shape annotation with a text block is required; no text block or shape creation, shape-border change, font lookup or new paint defaults. Transparent RGBA is still a present outline; equality/absence are admitted true no-ops. New inspect rows include optional annotation_text_outline raw summary; older omission is unavailable. The stored nullable outline preserves color, raw finite width including -0/out-of-UI values (nonfinite null) and dashed, independently of write eligibility. Existing owner/ref/focus/locks/live/pending/E22/nonroot fixed-point/atomic Undo/rollback/retry/notification contracts remain. No new model/schema/settings/resource/device permission."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_outline_schema_preserves_shape_stroke_and_shared_width() {
        let mut schema = json!({"properties":{},"allOf":[]});
        super::super::annotation_paint::extend(&mut schema);
        super::super::annotation_geometry::extend(&mut schema);
        let old = schema.clone();
        extend(&mut schema);
        assert_eq!(schema["properties"], old["properties"]);
        let prior = old["allOf"].as_array().unwrap();
        let current = schema["allOf"].as_array().unwrap();
        assert_eq!(&current[..prior.len()], prior.as_slice());
        assert_eq!(current.len(), prior.len() + 2);
        let set = &current[prior.len()]["then"];
        assert_eq!(
            set["required"],
            json!(["edit", "clip", "color", "width_millipixels"])
        );
        assert_eq!(set["additionalProperties"], false);
        assert_eq!(set["properties"].as_object().unwrap().len(), 4);
        assert_eq!(set["properties"]["color"], super::super::rgba_schema());
        let clear = &current[prior.len() + 1]["then"];
        assert_eq!(clear["required"], json!(["edit", "clip"]));
        assert_eq!(clear["additionalProperties"], false);
        assert_eq!(clear["properties"].as_object().unwrap().len(), 2);
    }
}
