//! One strict paused-seek branch on the existing single automation tool.
use serde_json::{Value, json};

pub(super) fn extend(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    // Command time is new; do not modify a pre-existing time schema or edit.time.
    command["properties"]
        .as_object_mut()
        .expect("command properties")
        .entry("time")
        .or_insert_with(super::signed_schema);
    let time = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,18})$","maxLength":19,"description":"Required canonical nonnegative signed-i64 CURRENT focused-composition ticks, exact/no frame snapping. Typed service checks i64 and current composition-end bounds."});
    command.as_object_mut().expect("command schema").entry("allOf").or_insert_with(||json!([])).as_array_mut().expect("command conditions").push(json!({
        "if":{"properties":{"command":{"const":"seek"}},"required":["command"]},
        "then":{"required":["command","time"],"properties":{"command":{"const":"seek"},"time":time},"additionalProperties":false}
    }));
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} seek takes required time as an exact canonical nonnegative signed-i64 tick STRING in the CURRENT focused composition clock, within0..current composition end including end. No source/container/frame ordinal interpretation, implicit focus change, clamp or frame snapping. A fresh current document reference and existing strong owner/ref/focus/session/lock admission are required; playing player, media preview, owned live edits/jobs/pending work/keyboard ownership refuse Busy, even an unchanged target. This is paused seek only, no play/pause/device command or history/model edit. Success returns seeked with required document,time,changed; no fictitious model revision or view token. View time can change without a model revision; exact retry returns its original receipt without replaying a seek after later user movement, while a new sequence observes current state. Existing single tool/old commands/edit.time/global tick schemas remain; no source/file/resource/capture/output/settings authority is added."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seek_schema_closes_one_command_and_preserves_existing_time_and_edit_schemas() {
        let mut tool = json!({"inputSchema":{"properties":{"command":{"description":"retained help","properties":{"command":{"type":"string"},"time":super::super::signed_schema(),"operations":{"items":{"properties":{"time":super::super::signed_schema()}}}},"allOf":[{"retained":true}]}}}});
        let old = tool.clone();
        extend(&mut tool);
        let command = &tool["inputSchema"]["properties"]["command"];
        let prior = &old["inputSchema"]["properties"]["command"];
        assert_eq!(command["properties"], prior["properties"]);
        let conditions = command["allOf"].as_array().unwrap();
        assert_eq!(conditions.len(), 2);
        assert_eq!(conditions[0], prior["allOf"][0]);
        let seek = &conditions[1]["then"];
        assert_eq!(seek["required"], json!(["command", "time"]));
        assert_eq!(seek["properties"].as_object().unwrap().len(), 2);
        assert_eq!(seek["additionalProperties"], false);
        assert_eq!(seek["properties"]["time"]["type"], "string");
        assert_eq!(
            seek["properties"]["time"]["pattern"],
            "^(?:0|[1-9][0-9]{0,18})$"
        );
        assert_eq!(seek["properties"]["time"]["maxLength"], 19);
        assert!(
            command["description"]
                .as_str()
                .unwrap()
                .starts_with("retained help ")
        );
        let mut fresh = json!({"inputSchema":{"properties":{"command":{"description":"retained help","properties":{}}}}});
        extend(&mut fresh);
        assert_eq!(
            fresh["inputSchema"]["properties"]["command"]["properties"]["time"],
            super::super::signed_schema()
        );
    }
}
