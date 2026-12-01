//! Explain byte-budgeted whole-row paging without adding a second command.
use serde_json::{Value, json};
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect limit is an upper bound per list, not an exact page size. Rich saved clip metadata may shorten a page to keep the unchanged 1MiB service reply bound. Only whole clip/marker rows are deferred, with original order, totals and accurate next_clip_offset/next_marker_offset; continue each list at its returned offset, or its total once complete. Existing raw-key truncation flags stay explicit and no stored data is deleted. At least one row from each nonempty requested list is returned if it fits; an individually oversized row/envelope returns resource_limit. Read-only paging preserves model/history/UI and existing exact retry receipts."
    ));
}
