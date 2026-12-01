//! New endpoint argument names keep all existing start/end tick schemas exact.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let end = json!({"type":"string","enum":["none","arrow","dot"]});
    edit["properties"]["start_end"] = end.clone();
    edit["properties"]["end_end"] = end.clone();
    edit["allOf"].as_array_mut().expect("existing edit conditions").push(json!({
        "if":{"properties":{"edit":{"const":"set_annotation_line_ends"}},"required":["edit"]},
        "then":{"required":["edit","clip","start_end","end_end"],"properties":{
            "edit":{"const":"set_annotation_line_ends"},"clip":super::unsigned_schema(),"start_end":end.clone(),"end_end":end
        },"additionalProperties":false}
    }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows add optional annotation_line_ends: none for a non-Line source, otherwise stored with ALL required start,end,freehand. Nested start/end are exact strings none/arrow/dot, freehand an actual Boolean; saved freehand Lines remain observable without an edit-permission or path-rendering claim. Older missing is unavailable. set_annotation_line_ends requires clip plus explicit start_end and end_end strings none/arrow/dot (not timeline start/end ticks), without defaults/coercion/object aliases. It changes only both ends of an existing unique unlocked CURRENT-focused Line annotation whose freehand is absent; sketch animation is allowed and unchanged. Non-Line or freehand Lines refuse even equal. No new shape/line/path/text, source/time/style/stroke/keys/sketch/geometry changes. Admitted equality is a true no-op; normal owner/ref/focus/locks/Busy/live/pending/E22/nonroot fixed-point/atomic rollback/one Undo/retry/changed notifications remain. Existing global and local start/end timeline tick schemas are untouched. No resources/path/file/device/output authority, renderer/model/schema/settings change."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annotation_line_ends_schema_closes_new_names_without_touching_timeline_ticks() {
        let mut schema = json!({"properties":{"start":super::super::signed_schema(),"end":super::super::signed_schema()},"allOf":[]});
        super::super::clip_picture_frame::extend(&mut schema);
        super::super::annotation_paint::extend(&mut schema);
        let old = schema.clone();
        extend(&mut schema);
        for (key, value) in old["properties"].as_object().unwrap() {
            assert_eq!(&schema["properties"][key], value);
        }
        let prior = old["allOf"].as_array().unwrap();
        let conditions = schema["allOf"].as_array().unwrap();
        assert_eq!(&conditions[..prior.len()], prior.as_slice());
        assert_eq!(conditions.len(), prior.len() + 1);
        assert_eq!(
            schema["properties"]["start_end"],
            json!({"type":"string","enum":["none","arrow","dot"]})
        );
        assert_eq!(
            schema["properties"]["start_end"],
            schema["properties"]["end_end"]
        );
        let set = &conditions[prior.len()]["then"];
        assert_eq!(
            set["required"],
            json!(["edit", "clip", "start_end", "end_end"])
        );
        assert_eq!(set["properties"].as_object().unwrap().len(), 4);
        assert_eq!(set["additionalProperties"], false);
        assert!(set["properties"].get("start").is_none());
        assert!(set["properties"].get("end").is_none());
        assert!(set["properties"]["start_end"].get("default").is_none());
        assert_eq!(
            schema["properties"].as_object().unwrap().len(),
            old["properties"].as_object().unwrap().len() + 2
        );
    }
}
