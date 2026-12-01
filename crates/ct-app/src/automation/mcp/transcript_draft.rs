//! No automation command may resolve an owned human transcript correction.
use serde_json::{Value, json};

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} The normal mutation-ready guard returns Busy while the current owned source-transcript row has an unapplied correction or a document-leave correction question is pending, even if the model is clean or the transcript viewer is hidden. Automation cannot discard, commit, normalize or finish that human text to admit an edit or approved project_open. Only local human controls resolve that question/correction. Returning text to its saved value removes the correction guard, but a pending leave question must also be dismissed; Keep editing itself does not commit or discard text. Pure inspect/grants/status reads remain available under their existing reference/ownership rules; Inspect can report busy without refusing the read. Owned job cancellation, recording Stop and retirement keep their existing cleanup exemptions. Exact retries retain their original receipt, so a prior Busy request is not automatically executed after human resolution: use a new sequence and current reference for a new command. No new wire discard/commit command, source access, persistent draft recovery or history operation is introduced."
    ));
}
