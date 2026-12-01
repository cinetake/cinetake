//! Append one closed stream-inspection branch to the existing shared MCP tool.
use serde_json::{Value, json};

pub(super) fn extend(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    command.as_object_mut().expect("command schema").entry("allOf").or_insert_with(|| json!([])).as_array_mut().expect("command conditions").push(json!({
        "if":{"properties":{"command":{"const":"inspect_media_streams"}},"required":["command"]},
        "then":{"required":["command","media","offset","limit"],"properties":{
            "command":{"const":"inspect_media_streams"},"media":super::unsigned_schema(),"offset":super::unsigned_schema(),
            "limit":{"type":"integer","minimum":1,"maximum":super::protocol::MAX_PAGE}
        },"additionalProperties":false}
    }));
    if let Some(old) = command["description"].as_str() {
        command["description"] = Value::String(format!(
            "{old} inspect_media_streams requires a fresh current document reference plus canonical unsigned media/offset and limit1..64. It resolves exactly one saved root MediaId even in child focus; absent or ambiguous identities refuse. Rows page saved videos then saved audios in vector order and report GLOBAL indices, never filtered ordinals. Video rows expose raw dimensions/clockwise rotation/required-nullable rational FPS; audio rows raw rate/channels. Both have a required-nullable literal title bounded to1024 UTF8 bytes and title_truncated. No paths/codecs/probes/source reads, normalization, validity or source/placement permission is implied. Busy/locked readonly access, retry snapshots and history/UI invariance retain the existing policy."
        ));
    }
}
