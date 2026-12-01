//! One relative saved-track move through the existing single MCP tool.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    edit["allOf"].as_array_mut().expect("existing edit conditions").push(json!({
        "if":{"properties":{"edit":{"const":"move_track"}},"required":["edit"]},
        "then":{
            "description":"Move one unique saved track ID relative to a different unique saved anchor ID in the CURRENT focused timeline. Required side reuses exactly above or below and requests immediate adjacency; track0 is bottom. No raw row index, arbitrary order/path or lock bypass. The core checks target/anchor identity and locks on every traversed track before moving; already immediately in the admitted relative order is a true no-op, while self-target refuses. Only track order changes: clips/source IDs/settings and unrelated fields remain. Normal owner/reference/Busy/live/pending/E22 correction guards, non-root fixed-point safety, atomic batch rollback, one Undo and exact retry receipts remain. Result identifies the moved saved track ID.",
            "required":["edit","track","anchor","side"],"properties":{
                "edit":{"const":"move_track"},"track":super::unsigned_schema(),
                "anchor":super::unsigned_schema(),"side":{"type":"string","enum":["above","below"]}
            },"additionalProperties":false
        }
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_track_schema_is_closed_explicit_and_retains_existing_conditions() {
        let old =
            json!({"properties":{"time":{"type":"string"}},"allOf":[{"kept":"old condition"}]});
        let mut schema = old.clone();
        extend(&mut schema);
        assert_eq!(schema["properties"], old["properties"]);
        assert_eq!(schema["allOf"][0], old["allOf"][0]);
        assert_eq!(schema["allOf"].as_array().unwrap().len(), 2);
        let conditional = &schema["allOf"][1];
        assert_eq!(
            conditional["if"]["properties"]["edit"]["const"],
            "move_track"
        );
        assert_eq!(
            conditional["then"]["required"],
            json!(["edit", "track", "anchor", "side"])
        );
        assert_eq!(conditional["then"]["additionalProperties"], false);
        assert_eq!(
            conditional["then"]["properties"]["track"],
            super::super::unsigned_schema()
        );
        assert_eq!(
            conditional["then"]["properties"]["anchor"],
            super::super::unsigned_schema()
        );
        assert_eq!(
            conditional["then"]["properties"]["side"]["enum"],
            json!(["above", "below"])
        );
    }
}
