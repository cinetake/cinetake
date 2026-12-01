//! The existing single MCP tool's saved-anchor relative insertion variant.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let side = json!({"type":"string","enum":["above","below"]});
    edit["properties"]["anchor"] = super::unsigned_schema();
    edit["properties"]["side"] = side.clone();
    edit["allOf"].as_array_mut().expect("existing edit conditions").push(json!({
        "if":{"properties":{"edit":{"const":"insert_track"}},"required":["edit"]},
        "then":{
            "description":"Insert one ordinary default empty track relative to a unique saved anchor TrackId in the CURRENT focused timeline. Required side is exactly above (ordinary vector position anchor+1) or below (anchor position). The unchanged anchor may be locally locked, like the existing UI; focused/ancestor scope locks still refuse. No raw row-index/name/new source permission. Result returns only the exact new saved TrackId. Existing owner/reference/Busy/live, atomic batch rollback, one Undo and exact retry rules remain; non-root insertion requires the existing safe Root-wrapper fixed point.",
            "required":["edit","anchor","side"],"properties":{"edit":{"const":"insert_track"},"anchor":super::unsigned_schema(),"side":side},
            "additionalProperties":false
        }
    }));
}
