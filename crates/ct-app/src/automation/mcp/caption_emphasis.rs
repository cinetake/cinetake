//! Close only the new exact font-flag edit, preserving older schema profiles.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    edit["properties"]["bold"] = json!({"type":"boolean"});
    edit["properties"]["italic"] = json!({"type":"boolean"});
    edit["allOf"].as_array_mut().unwrap().push(json!({
        "if":{"properties":{"edit":{"const":"set_caption_emphasis"}},"required":["edit"]},
        "then":{"required":["caption","bold","italic"],"properties":{
            "edit":{"const":"set_caption_emphasis"},
            "caption":super::unsigned_schema(),"bold":{"type":"boolean"},"italic":{"type":"boolean"}
        },"additionalProperties":false}
    }));
}
