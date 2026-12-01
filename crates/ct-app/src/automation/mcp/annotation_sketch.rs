//! Bounded existing sketch controls; shared duration fields retain old contracts.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let duration = json!({
        "type":"string","pattern":"^[1-9][0-9]*$","maxLength":11,
        "description":"Canonical signed-i64 clip-local duration ticks, 35280000..42336000000 inclusive (50ms..60s). The typed service checks the exact bounds; no clamping or source-time inference."
    });
    let rules = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    rules.push(json!({"if":{"properties":{"edit":{"const":"set_annotation_sketch"}},"required":["edit"]},"then":{
        "required":["edit","clip","duration"],"properties":{"edit":{"const":"set_annotation_sketch"},"clip":super::unsigned_schema(),"duration":duration},"additionalProperties":false}}));
    rules.push(json!({"if":{"properties":{"edit":{"const":"clear_annotation_sketch"}},"required":["edit"]},"then":{
        "required":["edit","clip"],"properties":{"edit":{"const":"clear_annotation_sketch"},"clip":super::unsigned_schema()},"additionalProperties":false}}));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} set_annotation_sketch requires clip and exact clip-local duration tick STRING35280000..42336000000 (50ms..60s). It sets only the existing sketch slot on a saved ordinary Line or Ellipse without freehand geometry. An absent slot becomes the normal two-key Linear drawing; an existing exact canonical drawing can change duration. Custom, trimmed, baked or malformed drawings refuse replacement. clear_annotation_sketch removes that slot, including custom drawings, on the same supported kinds. Neither command changes fill, stroke, geometry, line ends or other fields: configure visible stroke explicitly using existing paint commands. Optional inspect annotation_sketch is none for nonannotation, otherwise stored with required nullable sketch: null is absent; canonical has the exact positive saved duration tick STRING; custom has no guessed duration. A canonical legacy duration outside new-write bounds remains readable. This bounded structural summary is not a renderer, geometry, source or admission guarantee; missing older fields are unavailable. Existing owner/ref/focus/locks/live-edit/pending/E22/nonroot fixed-point/atomic rollback/one Undo/retry/noop/notification rules remain. No raw animation keys, paths, new model/schema/settings or resource/device/output authority."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annotation_sketch_schema_keeps_shared_durations_and_old_branches_exact() {
        let mut schema =
            json!({"properties":{"duration":super::super::duration_schema()},"allOf":[]});
        super::super::annotation_create::extend(&mut schema);
        let old = schema.clone();
        extend(&mut schema);
        assert_eq!(schema["properties"], old["properties"]);
        let old_rules = old["allOf"].as_array().unwrap();
        let rules = schema["allOf"].as_array().unwrap();
        assert_eq!(&rules[..old_rules.len()], old_rules.as_slice());
        assert_eq!(rules.len(), old_rules.len() + 2);
        let set = &rules[old_rules.len()]["then"];
        assert_eq!(set["required"], json!(["edit", "clip", "duration"]));
        assert_eq!(set["additionalProperties"], false);
        assert_eq!(set["properties"].as_object().unwrap().len(), 3);
        assert_ne!(set["properties"]["duration"], old["properties"]["duration"]);
        let clear = &rules[old_rules.len() + 1]["then"];
        assert_eq!(clear["required"], json!(["edit", "clip"]));
        assert_eq!(clear["additionalProperties"], false);
        assert_eq!(clear["properties"].as_object().unwrap().len(), 2);
    }
}
