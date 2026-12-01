//! One strict command on the existing single MCP automation tool.
use serde_json::{Value, json};

pub(super) fn extend(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let conditions = command
        .as_object_mut()
        .expect("command schema")
        .entry("allOf")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .expect("command conditions");
    conditions.push(json!({
        "if":{"properties":{"command":{"const":"focus_root"}},"required":["command"]},
        "then":{"required":["command"],"properties":{"command":{"const":"focus_root"}},"additionalProperties":false}
    }));
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} focus_root takes no command fields beyond its tag and requires the current document reference. It performs the ordinary return to the root GroupTab, with normal root local-view selection/playhead/range restoration, player pause and source-ownership revocation; child view state is not copied onto root. It refuses locked child scopes, human live edits, pending capture, keyboard ownership and owned jobs under existing guards. A fresh admitted already-root request is a true no-op without pause/hooks/history. Success returns focus_changed with changed and the actual fresh document reference; navigation changes its focus and navigation revision, not the project/Undo/dirty state. Old references refuse new work; exact retry returns its original receipt without re-navigation. This grants no arbitrary focus path, group edit, project open or source permission."
    ));
}
