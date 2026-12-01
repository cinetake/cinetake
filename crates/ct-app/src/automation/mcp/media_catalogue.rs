//! Append only the new root-media read schema/help to the shared MCP tool.
use serde_json::{Value, json};

pub(super) fn extend(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    command
        .as_object_mut()
        .expect("command schema")
        .entry("allOf")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .expect("command conditions")
        .push(json!({
            "if":{"properties":{"command":{"const":"inspect_media"}},"required":["command"]},
            "then":{"required":["command","offset","limit"],"properties":{
                "command":{"const":"inspect_media"},"offset":super::unsigned_schema(),
                "limit":{"type":"integer","minimum":1,"maximum":super::protocol::MAX_PAGE}
            },"additionalProperties":false}
        }));
    if let Some(old) = command["description"].as_str() {
        command["description"] = Value::String(format!(
            "{old} inspect_media requires the current document reference and canonical unsigned offset plus limit1..64. It pages only the root project's saved media vector, even in child focus. Rows contain bounded literal names, saved MediaIds, raw container-duration ticks/is_still/kind, total video/audio counts and only first GLOBAL stream metadata (raw encoded dimensions/rotation/FPS or audio rate/channels). Required nullable summaries use explicit null, not missing defaults. No paths, codecs, titles, probes or child/source traversal. Ready is only runtime cache status; current_import only matching approved actual import snapshot membership in this session. Neither implies placement permission or valid/renderable media. Existing busy/locked readonly/ref/retry/history rules remain."
        ));
    }
}
