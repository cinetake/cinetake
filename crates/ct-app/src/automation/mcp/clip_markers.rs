//! Closed clip-source marker branches; timeline marker clocks remain unchanged.
use super::protocol;
use serde_json::{Value, json};

fn positive_id() -> Value {
    let mut schema = super::unsigned_schema();
    schema["pattern"] = json!("^[1-9][0-9]*$");
    schema
}

fn source_ticks() -> Value {
    json!({"type":"string","pattern":"^(0|[1-9][0-9]*)$","maxLength":19,
        "description":"Canonical nonnegative signed-i64 clip-source ticks; no timeline/source-time conversion or clamp. The typed service checks overflow and any known source length."})
}

pub(super) fn extend_edits(edit: &mut Value) {
    edit["properties"]
        .as_object_mut()
        .expect("edit properties")
        .entry("source_time")
        .or_insert_with(source_ticks);
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    for tag in ["add_clip_marker", "update_clip_marker"] {
        conditions.push(json!({
            "if":{"properties":{"edit":{"const":tag}},"required":["edit"]},
            "then":{"required":["edit","clip","marker","source_time","label"],"properties":{
                "edit":{"const":tag},"clip":positive_id(),"marker":positive_id(),"source_time":source_ticks(),
                "label":{"type":"string","maxLength":protocol::MAX_TEXT_BYTES,"not":{"pattern":r"\u0000"},"description":"Literal label including empty/Unicode/multiline text; at most4096UTF8bytes, noNUL. The schema character bound is a hint; typed byte admission is authoritative."}
            },"additionalProperties":false}
        }));
    }
    conditions.push(json!({
        "if":{"properties":{"edit":{"const":"remove_clip_marker"}},"required":["edit"]},
        "then":{"required":["edit","clip","marker"],"properties":{
            "edit":{"const":"remove_clip_marker"},"clip":positive_id(),"marker":positive_id()
        },"additionalProperties":false}
    }));
}

pub(super) fn extend(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let properties = command["properties"]
        .as_object_mut()
        .expect("command properties");
    properties
        .entry("clip")
        .or_insert_with(super::unsigned_schema);
    properties
        .entry("offset")
        .or_insert_with(super::unsigned_schema);
    properties
        .entry("limit")
        .or_insert_with(|| json!({"type":"integer","minimum":1,"maximum":protocol::MAX_PAGE}));
    command.as_object_mut().expect("command schema").entry("allOf").or_insert_with(||json!([])).as_array_mut().expect("command conditions").push(json!({
        "if":{"properties":{"command":{"const":"inspect_clip_markers"}},"required":["command"]},
        "then":{"required":["command","clip","offset","limit"],"properties":{
            "command":{"const":"inspect_clip_markers"},"clip":positive_id(),"offset":super::unsigned_schema(),
            "limit":{"type":"integer","minimum":1,"maximum":protocol::MAX_PAGE}
        },"additionalProperties":false}
    }));
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} inspect_clip_markers requires a fresh current DocumentRef, positive canonical clip ID STRING, canonical unsigned offset STRING and integer limit1..64. It reads one uniquely saved CURRENT focused clip's source-clock marker vector in stored order, including trim-hidden/legacy negative source ticks, without sorting, validation, source lookup, decoding, seek or path output. clip_markers_info returns document,clip,marker_count,markers,next_offset; each row has id,source_time,label,label_truncated, with literal UTF8-safe1024-byte read labels. add_clip_marker and update_clip_marker require ALL clip,marker,source_time,label; remove_clip_marker requires ONLY clip,marker. Both IDs are explicit positive canonicalU64 STRINGs, marker local to that clip, not an automatic ID or timeline-lane marker. New source_time is a canonical nonnegative signed-i64 tick STRING; a known source length must be positive and source_time strictly below it, never clamped or reinterpreted. Labels use the unchanged4096UTF8byte/noNUL literal policy, including empty strings. Add requires an unused local ID; Update/Remove one unique existing local ID. Add/Update use ordinary source-time/ID sorting; a removed clip/marker identity remains retired for this batch. Common current-owner/ref/focus/live/clip-track/ancestor-lock admission, atomic rollback, one Undo, true admitted equality/noop and retry rules remain. No source edits, implicit selection/range/playhead changes or new grants/resources are introduced."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_marker_schema_is_closed_and_preserves_existing_clock_conditions() {
        let mut edit = json!({"properties":{
            "clip":super::super::unsigned_schema(),"marker":super::super::unsigned_schema(),
            "time":super::super::signed_schema(),"label":{"type":"string","maxLength":protocol::MAX_TEXT_BYTES}
        },"allOf":[{"if":{"properties":{"edit":{"const":"add_marker"}}},"then":{"retained":true}}]});
        let prior_edit = edit.clone();
        extend_edits(&mut edit);
        for (key, value) in prior_edit["properties"].as_object().unwrap() {
            assert_eq!(&edit["properties"][key], value);
        }
        let old_conditions = prior_edit["allOf"].as_array().unwrap();
        let conditions = edit["allOf"].as_array().unwrap();
        assert_eq!(
            &conditions[..old_conditions.len()],
            old_conditions.as_slice()
        );
        assert_eq!(conditions.len(), old_conditions.len() + 3);
        for (index, tag) in [
            "add_clip_marker",
            "update_clip_marker",
            "remove_clip_marker",
        ]
        .into_iter()
        .enumerate()
        {
            let rule = &conditions[old_conditions.len() + index]["then"];
            let expected = if index == 2 {
                json!(["edit", "clip", "marker"])
            } else {
                json!(["edit", "clip", "marker", "source_time", "label"])
            };
            assert_eq!(rule["required"], expected);
            assert_eq!(
                rule["properties"].as_object().unwrap().len(),
                if index == 2 { 3 } else { 5 }
            );
            assert_eq!(rule["properties"]["edit"]["const"], tag);
            assert_eq!(rule["additionalProperties"], false);
            for field in ["clip", "marker"] {
                assert_eq!(rule["properties"][field]["type"], "string");
                assert_eq!(rule["properties"][field]["pattern"], "^[1-9][0-9]*$");
            }
            if index < 2 {
                assert_eq!(rule["properties"]["source_time"], source_ticks());
                assert_eq!(
                    rule["properties"]["label"]["maxLength"],
                    protocol::MAX_TEXT_BYTES
                );
            }
        }
        let mut tool = json!({"inputSchema":{"properties":{"command":{"description":"old help","properties":{
            "clip":super::super::unsigned_schema(),"offset":super::super::unsigned_schema(),
            "limit":{"type":"integer","minimum":1,"maximum":64},"operations":{"items":prior_edit}
        },"allOf":[{"retained":true}]}}}});
        let old_tool = tool.clone();
        extend(&mut tool);
        let command = &tool["inputSchema"]["properties"]["command"];
        let prior = &old_tool["inputSchema"]["properties"]["command"];
        assert_eq!(command["properties"], prior["properties"]);
        assert_eq!(command["allOf"][0], prior["allOf"][0]);
        assert_eq!(command["allOf"].as_array().unwrap().len(), 2);
        let inspect = &command["allOf"][1]["then"];
        assert_eq!(
            inspect["required"],
            json!(["command", "clip", "offset", "limit"])
        );
        assert_eq!(inspect["properties"].as_object().unwrap().len(), 4);
        assert_eq!(inspect["additionalProperties"], false);
        assert_eq!(inspect["properties"]["clip"], positive_id());
        assert_eq!(
            inspect["properties"]["offset"],
            super::super::unsigned_schema()
        );
        assert_eq!(
            inspect["properties"]["limit"],
            json!({"type":"integer","minimum":1,"maximum":64})
        );
        assert!(
            command["description"]
                .as_str()
                .unwrap()
                .starts_with("old help ")
        );
        // The real, single tool advertises and connects all four new branches.
        let connected = super::super::tool();
        let command = &connected["inputSchema"]["properties"]["command"];
        assert!(
            command["properties"]["command"]["enum"]
                .as_array()
                .unwrap()
                .contains(&json!("inspect_clip_markers"))
        );
        assert!(
            command["allOf"]
                .as_array()
                .unwrap()
                .iter()
                .any(|rule| rule["if"]["properties"]["command"]["const"] == "inspect_clip_markers")
        );
        let edits = &command["properties"]["operations"]["items"];
        for tag in [
            "add_clip_marker",
            "update_clip_marker",
            "remove_clip_marker",
        ] {
            assert!(
                edits["properties"]["edit"]["enum"]
                    .as_array()
                    .unwrap()
                    .contains(&json!(tag))
            );
            assert!(
                edits["allOf"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|rule| rule["if"]["properties"]["edit"]["const"] == tag)
            );
        }
    }
}
