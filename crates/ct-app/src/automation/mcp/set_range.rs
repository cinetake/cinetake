//! Closed view-range commands; existing timeline tick schemas are untouched.
use serde_json::{Value, json};

pub(super) fn extend(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let properties = command["properties"]
        .as_object_mut()
        .expect("command properties");
    properties
        .entry("start")
        .or_insert_with(super::signed_schema);
    properties.entry("end").or_insert_with(super::signed_schema);
    let ticks = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,18})$","maxLength":19,"description":"Required canonical nonnegative signed-i64 CURRENT focused-composition ticks. Typed service enforces start<end and current composition bounds, without frame snapping/clamp."});
    let conditions = command
        .as_object_mut()
        .expect("command schema")
        .entry("allOf")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .expect("command conditions");
    conditions.push(json!({"if":{"properties":{"command":{"const":"set_range"}},"required":["command"]},"then":{
        "required":["command","start","end"],"properties":{"command":{"const":"set_range"},"start":ticks.clone(),"end":ticks},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"command":{"const":"clear_range"}},"required":["command"]},"then":{
        "required":["command"],"properties":{"command":{"const":"clear_range"}},"additionalProperties":false}}));
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} set_range requires explicit start/end as canonical nonnegative signed-i64 tick STRINGs in the CURRENT focused composition, with start<end and current-end bounds checked by the typed service/core. No source/container/frame-ordinal interpretation, implicit focus, frame snapping, clamp or arbitrary paths. clear_range accepts only its command tag and explicitly removes the view range. Fresh current document reference and existing owner/ref/focus/Busy/live/pending/job/keyboard/scope admission remain, including equality or absent clear. Success returns range_changed with ALL required document,range,changed; range is explicit null on clear or exact start/end tick object, missing range is malformed. This controls existing UI view range without model/history/dirty edits or fictitious revision/view token, no play/seek/export/file/source authority. Exact retries retain original receipts without reapplying after later UI movement; new sequences use current state. Existing global/local start/end tick schemas and old command branches remain exact. No resources/device/output/settings or model/schema changes."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_range_schema_closes_both_commands_and_keeps_old_tick_properties_exact() {
        let mut tool = json!({"inputSchema":{"properties":{"command":{"description":"retained help","properties":{"start":super::super::signed_schema(),"end":super::super::signed_schema(),"operations":{"items":{"properties":{"start":super::super::signed_schema(),"end":super::super::signed_schema()}}}},"allOf":[{"retained":true}]}}}});
        let old = tool.clone();
        extend(&mut tool);
        let command = &tool["inputSchema"]["properties"]["command"];
        let prior = &old["inputSchema"]["properties"]["command"];
        assert_eq!(command["properties"], prior["properties"]);
        let conditions = command["allOf"].as_array().unwrap();
        assert_eq!(conditions.len(), 3);
        assert_eq!(conditions[0], prior["allOf"][0]);
        let set = &conditions[1]["then"];
        assert_eq!(set["required"], json!(["command", "start", "end"]));
        assert_eq!(set["properties"].as_object().unwrap().len(), 3);
        assert_eq!(set["additionalProperties"], false);
        assert_eq!(set["properties"]["start"], set["properties"]["end"]);
        assert_eq!(
            set["properties"]["start"]["pattern"],
            "^(?:0|[1-9][0-9]{0,18})$"
        );
        let clear = &conditions[2]["then"];
        assert_eq!(clear["required"], json!(["command"]));
        assert_eq!(clear["properties"].as_object().unwrap().len(), 1);
        assert_eq!(clear["additionalProperties"], false);
        assert!(
            command["description"]
                .as_str()
                .unwrap()
                .starts_with("retained help ")
        );
        let mut fresh = json!({"inputSchema":{"properties":{"command":{"description":"retained help","properties":{}}}}});
        extend(&mut fresh);
        for name in ["start", "end"] {
            assert_eq!(
                fresh["inputSchema"]["properties"]["command"]["properties"][name],
                super::super::signed_schema()
            );
        }
    }
}
