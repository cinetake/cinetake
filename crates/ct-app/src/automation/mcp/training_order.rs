//! Separate placement field; never widen existing TrackSide or replace anchor.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let properties = edit["properties"].as_object_mut().expect("edit properties");
    properties
        .entry("item")
        .or_insert_with(super::unsigned_schema);
    properties
        .entry("anchor")
        .or_insert_with(super::unsigned_schema);
    let placement = json!({"type":"string","enum":["before","after"]});
    properties
        .entry("placement")
        .or_insert_with(|| placement.clone());
    let mut positive = super::unsigned_schema();
    positive["pattern"] = json!("^[1-9][0-9]*$");
    edit["allOf"].as_array_mut().expect("existing edit conditions").push(json!({
        "if":{"properties":{"edit":{"const":"move_training_item"}},"required":["edit"]},"then":{
            "required":["edit","item","anchor","placement"],"properties":{"edit":{"const":"move_training_item"},"item":positive.clone(),"anchor":positive,"placement":placement},"additionalProperties":false}
    }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} move_training_item requires item and anchor as positive distinct canonicalU64 saved trainingID STRINGs plus placement EXACT string before or after; no defaults/coercion/object aliases. Placement is deliberately separate from track side above/below, which remains unchanged. Core resolves both identities in accepted ROOT question/hotspot storage and its appropriate saved-order lane; missing/ambiguous/cross-kind or either ID retired in this batch refuse, no type/lane conversion, text/clock normalization or row index. It reorders only the addressed existing item relative to an explicit anchor; all IDs/text/times/answers/rectangles/pass percent/other data stay. Current ROOT focus/every root track incl empty unlocked and normal owner/ref/Busy/live/pending/E22/atomic rollback/one Undo/retry/changed-notification guards apply even equality; already immediate admitted order is a true no-op. Result move_training_item echoes required item,anchor,placement (Rust side). Existing global anchor, side and all old schema/TrackSide branches are untouched, no arbitrary paths/URLs, sources, learner attempts or file/device/output/export/settings/model/schema authority."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn training_order_schema_adds_one_closed_placement_without_replacing_anchor_or_track_side() {
        let mut edit = json!({"properties":{},"allOf":[]});
        super::super::insert_track::extend(&mut edit);
        super::super::move_track::extend(&mut edit);
        super::super::training_questions::extend(&mut edit);
        let old = edit.clone();
        extend(&mut edit);
        for (key, value) in old["properties"].as_object().unwrap() {
            assert_eq!(&edit["properties"][key], value);
        }
        let prior = old["allOf"].as_array().unwrap();
        let conditions = edit["allOf"].as_array().unwrap();
        assert_eq!(&conditions[..prior.len()], prior.as_slice());
        assert_eq!(conditions.len(), prior.len() + 1);
        assert_eq!(
            edit["properties"]["side"],
            json!({"type":"string","enum":["above","below"]})
        );
        assert_eq!(
            edit["properties"]["placement"],
            json!({"type":"string","enum":["before","after"]})
        );
        let rule = &conditions[prior.len()]["then"];
        assert_eq!(
            rule["required"],
            json!(["edit", "item", "anchor", "placement"])
        );
        assert_eq!(rule["properties"].as_object().unwrap().len(), 4);
        assert_eq!(rule["additionalProperties"], false);
        assert!(rule["properties"].get("side").is_none());
        assert_eq!(rule["properties"]["anchor"]["pattern"], "^[1-9][0-9]*$");
        assert_eq!(
            rule["properties"]["placement"],
            edit["properties"]["placement"]
        );
        assert_eq!(
            edit["properties"].as_object().unwrap().len(),
            old["properties"].as_object().unwrap().len() + 2
        );
    }
}
