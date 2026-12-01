//! Close only the new empty-track removal edit on the existing single tool.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    edit["allOf"].as_array_mut().expect("existing edit conditions").push(json!({
        "if":{"properties":{"edit":{"const":"remove_track"}},"required":["edit"]},
        "then":{
            "description":"Remove one unique saved TrackId from the CURRENT focused timeline, only when unlocked and empty. No row-index/child/global fallback, recursive deletion or automatic replacement. The ordinary model removal must leave exactly the original track vector minus this row and no other content change; referenced side effects refuse atomically. Returns the same removed saved TrackId. Existing owner/reference/Busy/live/scope-lock, batch rollback, one Undo and exact retry rules apply. No new source access or implicit selection/focus/navigation.",
            "required":["edit","track"],"properties":{"edit":{"const":"remove_track"},"track":super::unsigned_schema()},
            "additionalProperties":false
        }
    }));
}
