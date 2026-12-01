//! Required null-or-canonical display height on the existing atomic edit tool.
use serde_json::{Value, json};

fn height_schema() -> Value {
    json!({"anyOf":[{"type":"null"},{"type":"string","pattern":"^(5[89]|[6-9][0-9]|1[0-9]{2}|2[0-3][0-9]|240)$","maxLength":3}],
        "description":"Required: explicit null restores default storage; otherwise a canonical unsigned decimal STRING58..240pixels. Ordinary58 also stores the default, never an implicit missing value."})
}

pub(super) fn extend(edit: &mut Value) {
    edit["properties"]
        .as_object_mut()
        .expect("edit properties")
        .entry("height")
        .or_insert_with(height_schema);
    let mut id = super::unsigned_schema();
    id["pattern"] = json!("^[1-9][0-9]*$");
    edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions")
        .push(json!({
            "if":{"properties":{"edit":{"const":"set_track_height"}},"required":["edit"]},
            "then":{"required":["edit","track","height"],"properties":{
                "edit":{"const":"set_track_height"},"track":id,"height":height_schema()
            },"additionalProperties":false}
        }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} set_track_height requires a positive canonical saved track ID STRING in the CURRENT focused timeline and an EXPLICIT height member: null restores default storage; otherwise canonical unsigned decimal STRING58..240 uses the existing display-height setter (58storesNone). Missing/numeric JSON/float/coercion/clamp refuses. Existing scope/ancestor/track locks, strong owner/ref, Busy/live/pending guards apply even on equality; focused merges retain the fixed-point guard. Equal admitted stored height is a true no-op; changed height is one ordinary atomic batch Undo. Only per-track display metadata changes, no user setting/source/clip/time/volume/layout changes. Each new inspect_tracks row includes optional height: null means saved defaultNone, a canonical unsigned STRING means the EXACT raw stored u16, including0/out-of-range values without clamping. Missing height in older replies is unavailable, not an inferred default; presentnull stays distinguishable through decoding. Read metadata is not setter admission or validation."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_height_schema_closes_required_nullable_value_and_keeps_old_track_rules() {
        let mut edit = json!({"properties":{
            "track":super::super::unsigned_schema(),"muted":{"type":"boolean"},"height_millipixels":{"retained":true}
        },"allOf":[{"if":{"properties":{"edit":{"const":"set_track_muted"}}},"then":{"retained":true}}]});
        let old = edit.clone();
        extend(&mut edit);
        for (name, value) in old["properties"].as_object().unwrap() {
            assert_eq!(&edit["properties"][name], value);
        }
        assert_eq!(edit["allOf"][0], old["allOf"][0]);
        assert_eq!(edit["allOf"].as_array().unwrap().len(), 2);
        let height = &edit["allOf"][1]["then"];
        assert_eq!(height["required"], json!(["edit", "track", "height"]));
        assert_eq!(height["properties"].as_object().unwrap().len(), 3);
        assert_eq!(height["additionalProperties"], false);
        assert_eq!(height["properties"]["track"]["pattern"], "^[1-9][0-9]*$");
        assert_eq!(height["properties"]["height"], height_schema());
        let choices = height["properties"]["height"]["anyOf"].as_array().unwrap();
        assert_eq!(choices.len(), 2);
        assert_eq!(choices[0], json!({"type":"null"}));
        assert_eq!(choices[1]["type"], "string");
        assert_eq!(
            choices[1]["pattern"],
            "^(5[89]|[6-9][0-9]|1[0-9]{2}|2[0-3][0-9]|240)$"
        );
        assert_eq!(choices[1]["maxLength"], 3);
        let mut tool = json!({"inputSchema":{"properties":{"command":{"description":"old help","properties":{"operations":{"items":edit}}}}}});
        let prior_schema = tool["inputSchema"].clone();
        describe(&mut tool);
        let command = &tool["inputSchema"]["properties"]["command"];
        assert_eq!(
            command["properties"],
            prior_schema["properties"]["command"]["properties"]
        );
        assert!(
            command["description"]
                .as_str()
                .unwrap()
                .starts_with("old help ")
        );
        let connected = super::super::tool();
        let actual =
            &connected["inputSchema"]["properties"]["command"]["properties"]["operations"]["items"];
        assert!(
            actual["properties"]["edit"]["enum"]
                .as_array()
                .unwrap()
                .contains(&json!("set_track_height"))
        );
        let rule = actual["allOf"]
            .as_array()
            .unwrap()
            .iter()
            .find(|rule| rule["if"]["properties"]["edit"]["const"] == "set_track_height")
            .unwrap();
        assert_eq!(rule["then"]["properties"]["height"], height_schema());
    }
}
