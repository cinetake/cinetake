//! Narrow ordinary grouping, not arbitrary flattening or focus/clipboard control.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({"if":{"properties":{"edit":{"const":"group_clips"}},"required":["edit"]},"then":{"required":["edit","clips"],"properties":{"edit":{"const":"group_clips"},"clips":{"type":"array","minItems":1,"maxItems":64,"uniqueItems":true,"items":super::unsigned_schema()}},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"ungroup_clip"}},"required":["edit"]},"then":{"required":["edit","clip"],"properties":{"edit":{"const":"ungroup_clip"},"clip":super::unsigned_schema()},"additionalProperties":false}}));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} group_clips is an edit_batch operation requiring1..64 unique explicit canonical saved clip IDs in the CURRENT focused timeline. The initial core profile admits ordinary Media/Color sources and at most64 local tracks; all required partners must already be requested, with no implicit expansion. It reuses the ordinary model grouping into a neutral unnamed Group, returns its saved group ID and takes no name argument. ungroup_clip requires one saved current-focus Group clip; the initial profile is a neutral normal-speed full untrimmed Group with supported ordinary Media/Color children, not general flattening of effects, nested/retimed/trimmed compositions. It returns the created child IDs. Core unique-identity/full-partner/locks/model-boundary/checked-clock guards and normal owner/reference/focus/Busy/live/pending/E22 correction/atomic rollback/one Undo/retry/nonroot fixed-point safety remain. No auto-focus, selection or user clipboard mutation is introduced, nor arbitrary paths/source acquisition/output/device permission."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn group_schema_closes_explicit_ids_only_and_preserves_prior_conditions() {
        let old = json!({"properties":{"kept":{"type":"string"}},"allOf":[{"kept":"existing condition"}]});
        let mut schema = old.clone();
        extend(&mut schema);
        assert_eq!(schema["properties"], old["properties"]);
        let rules = schema["allOf"].as_array().unwrap();
        assert_eq!(rules[0], old["allOf"][0]);
        assert_eq!(rules.len(), 3);
        assert_eq!(rules[1]["then"]["required"], json!(["edit", "clips"]));
        assert_eq!(rules[1]["then"]["additionalProperties"], false);
        let clips = &rules[1]["then"]["properties"]["clips"];
        assert_eq!(clips["minItems"], 1);
        assert_eq!(clips["maxItems"], 64);
        assert_eq!(clips["uniqueItems"], true);
        assert_eq!(clips["items"], super::super::unsigned_schema());
        assert_eq!(rules[2]["then"]["required"], json!(["edit", "clip"]));
        assert_eq!(rules[2]["then"]["additionalProperties"], false);
        assert_eq!(
            rules[2]["then"]["properties"]["clip"],
            super::super::unsigned_schema()
        );
    }
}
