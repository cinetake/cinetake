//! Close only the new no-argument ordinary-track edit on the existing tool.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    edit["allOf"].as_array_mut().expect("existing edit conditions").push(json!({
        "if":{"properties":{"edit":{"const":"add_track"}},"required":["edit"]},
        "then":{
            "description":"Append one ordinary default track to the current focused timeline. No arguments, implicit selection, placement or new source permission. Returns its exact allocated saved TrackId; inspect_tracks provides position and metadata. Existing batch guards, one Undo, atomic rollback and exact retry apply.",
            "required":["edit"],"properties":{"edit":{"const":"add_track"}},"additionalProperties":false
        }
    }));
}
