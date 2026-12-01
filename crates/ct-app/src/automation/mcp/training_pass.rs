//! Expose only the existing root training threshold in the shared typed batch.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let percent = json!({"type":"integer","minimum":0,"maximum":100});
    edit["properties"]["percent"] = percent.clone();
    edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions")
        .push(json!({
            "if":{"properties":{"edit":{"const":"set_training_pass_percent"}},"required":["edit"]},
            "then":{"required":["edit","percent"],"properties":{
                "edit":{"const":"set_training_pass_percent"},"percent":percent
            },"additionalProperties":false}
        }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} set_training_pass_percent is an edit_batch operation with required actual JSON integer percent0..100; strings, floating JSON numbers, omitted values and extra fields refuse. It changes only accepted ROOT project training.pass_percent. Child focus refuses, even equality. Every root track, including empty tracks, and the scope must be unlocked, with the existing current-owner/reference, idle/live-edit/pending-capture and atomic-batch guards. All question/hotspot IDs, order, text, times, answers, rectangles, timeline, source/media and settings remain unchanged. This scalar edit does not validate or normalize unrelated saved training metadata or grant HTML/export admission; out-of-content metadata remains saveable under its existing policy. Valid admitted equality is a true no-op with no new history, live-edit finish or job cancellation. A changed batch has one ordinary Undo and exact retries reuse its original receipt. InspectTraining reads the saved root pass_percent through its existing bounded authoring-metadata interface. No learner/attempt state, new question/hotspot authoring, device, path or publication authority is introduced."
    ));
}
