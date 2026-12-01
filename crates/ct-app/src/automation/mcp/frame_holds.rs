//! Closed E12 frame-hold operations, not source-region visual freeze settings.
use serde_json::{Value, json};

fn length_schema() -> Value {
    let minimum = ct_model::timeline::MIN_CLIP_DURATION.ticks();
    json!({"type":"string","pattern":"^(705[6-9][0-9]{2}|70[6-9][0-9]{3}|7[1-9][0-9]{4}|[89][0-9]{5}|[1-9][0-9]{6,18})$","maxLength":19,
        "description":format!("Required canonical signed-i64 tick STRING, at least {minimum} ticks (existing minimum clip duration). Typed i64/service overflow checks are authoritative; no float, frame count, FPS argument or clamping.")})
}

pub(super) fn extend(edit: &mut Value) {
    edit["properties"]
        .as_object_mut()
        .expect("edit properties")
        .entry("length")
        .or_insert_with(length_schema);
    let time = json!({"type":"string","pattern":"^(0|[1-9][0-9]*)$","maxLength":19,
        "description":"Exact nonnegative ROOT timeline tick STRING for Freeze Frame, not source time or an implicit seek. Typed signed-i64 bounds and runtime checked insertion admission remain."});
    let mut id = super::unsigned_schema();
    id["pattern"] = json!("^[1-9][0-9]*$");
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({
        "if":{"properties":{"edit":{"const":"freeze_frame"}},"required":["edit"]},
        "then":{"required":["edit","time","length"],"properties":{
            "edit":{"const":"freeze_frame"},"time":time,"length":length_schema()
        },"additionalProperties":false}
    }));
    conditions.push(json!({
        "if":{"properties":{"edit":{"const":"hold_frames"}},"required":["edit"]},
        "then":{"required":["edit","clips","edge","length"],"properties":{
            "edit":{"const":"hold_frames"},"clips":{"type":"array","minItems":1,"maxItems":super::protocol::MAX_EDIT_CLIPS,"uniqueItems":true,"items":id},
            "edge":{"type":"string","enum":["start","end"]},"length":length_schema()
        },"additionalProperties":false}
    }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    let minimum = ct_model::timeline::MIN_CLIP_DURATION.ticks();
    command["description"] = json!(format!(
        "{old} freeze_frame and hold_frames expose the existing E12 editor frame-hold operations in edit_batch, distinct from visual set_clip_freeze_region. freeze_frame requires time and length as canonical signed-i64 decimal STRINGs: exact ROOT timeline time>=0, length>={minimum}ticks (minimum clip duration). hold_frames requires 1..64 unique positive explicit saved clip ID STRINGs, edge string start or end (Hold First/Last), and the same required length. No time inference, caller FPS/frame index/options, path or partial/default arguments. Initial runtime domain requires ROOT focus, at most64 total existing root clips, no nested Group, supported saved source clocks/bindings and no nonempty locked track before global time insertion. Core checks complete partner/lock/source/collision/overflow admission before ordinary model operations; source clocks, paused audio, caption/marker following, returned still IDs and normal packing retain the editor's existing semantics. Actor uses the project's frame rate for HoldFrames, never a caller override. Each result has created IDs in ordinary model order; no automatic selection of those IDs, seek/range or setting mutation is introduced. Use SelectClips explicitly if desired. Fresh owner/ref/Busy/live/pending guards, atomic rollback/one Undo, changed notifications and exact receipt retry remain shared. No source/resource grant, decoder, word/speech, file/output/device authority or project-schema change is added."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_hold_schema_closes_new_operations_without_changing_old_time_edge_or_clip_rules() {
        assert_eq!(ct_model::timeline::MIN_CLIP_DURATION.ticks(), 705600);
        let mut edit = json!({"properties":{
            "time":super::super::signed_schema(),"edge":{"type":"string","enum":["start","end"]},
            "clips":{"type":"array","items":super::super::unsigned_schema()},"frame":{"retained":true}
        },"allOf":[{"retained":"old conditional"}]});
        let before = edit.clone();
        extend(&mut edit);
        for (field, value) in before["properties"].as_object().unwrap() {
            assert_eq!(&edit["properties"][field], value);
        }
        assert_eq!(edit["allOf"][0], before["allOf"][0]);
        assert_eq!(edit["allOf"].as_array().unwrap().len(), 3);
        let freeze = &edit["allOf"][1]["then"];
        let hold = &edit["allOf"][2]["then"];
        assert_eq!(freeze["required"], json!(["edit", "time", "length"]));
        assert_eq!(hold["required"], json!(["edit", "clips", "edge", "length"]));
        for (rule, fields) in [(freeze, 3), (hold, 4)] {
            assert_eq!(rule["additionalProperties"], false);
            assert_eq!(rule["properties"].as_object().unwrap().len(), fields);
            assert_eq!(rule["properties"]["length"], length_schema());
        }
        assert_eq!(freeze["properties"]["time"]["type"], "string");
        assert_eq!(freeze["properties"]["time"]["pattern"], "^(0|[1-9][0-9]*)$");
        assert_eq!(hold["properties"]["clips"]["minItems"], 1);
        assert_eq!(hold["properties"]["clips"]["maxItems"], 64);
        assert_eq!(hold["properties"]["clips"]["uniqueItems"], true);
        assert_eq!(
            hold["properties"]["clips"]["items"]["pattern"],
            "^[1-9][0-9]*$"
        );
        assert_eq!(
            hold["properties"]["edge"],
            json!({"type":"string","enum":["start","end"]})
        );
        let mut tool = json!({"inputSchema":{"properties":{"command":{"description":"old help","properties":{"operations":{"items":edit}}}}}});
        let old_properties = tool["inputSchema"]["properties"]["command"]["properties"].clone();
        describe(&mut tool);
        assert_eq!(
            tool["inputSchema"]["properties"]["command"]["properties"],
            old_properties
        );
        assert!(
            tool["inputSchema"]["properties"]["command"]["description"]
                .as_str()
                .unwrap()
                .starts_with("old help ")
        );
        let connected = super::super::tool();
        let actual =
            &connected["inputSchema"]["properties"]["command"]["properties"]["operations"]["items"];
        for tag in ["freeze_frame", "hold_frames"] {
            assert!(
                actual["properties"]["edit"]["enum"]
                    .as_array()
                    .unwrap()
                    .contains(&json!(tag))
            );
            assert!(
                actual["allOf"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|rule| rule["if"]["properties"]["edit"]["const"] == tag)
            );
        }
        assert_eq!(actual["properties"]["length"], length_schema());
    }
}
