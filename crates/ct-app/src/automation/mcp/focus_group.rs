//! Explicit one-level Group entry on the existing single MCP tool.
use serde_json::{Value, json};

pub(super) fn extend(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    command["properties"]["clip"] = super::unsigned_schema();
    let conditions = command
        .as_object_mut()
        .expect("command schema")
        .entry("allOf")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .expect("command conditions");
    conditions.push(json!({
        "if":{"properties":{"command":{"const":"focus_group"}},"required":["command"]},
        "then":{"required":["command","clip"],"properties":{"command":{"const":"focus_group"},"clip":super::unsigned_schema()},"additionalProperties":false}
    }));
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} focus_group takes required clip as a canonical unsigned saved ClipId and the current document reference. It opens exactly that unique Group clip in the current timeline through ordinary GroupTabs navigation, one level only. No row index, selection/global lookup, arbitrary path, automatic ancestor search or source permission is provided. Missing/ambiguous/nonGroup targets, local or ancestor locks, malformed/depth-capped paths, unrepresentable destination last-clip end, live edits, pending capture, keyboard ownership and owned jobs refuse under normal guards. Normal navigation pauses playback, restores that tab's local selection/playhead/range and revokes held source actions, without changing project/Undo/dirty state. Success returns group_focused with clip and the actual fresh document including its changed focus/navigation revision. A new request interprets clip within the new scope; it is not an already-open no-op. Old refs refuse; exact retries retain their original receipt without entering again."
    ));
}
