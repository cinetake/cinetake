//! Close only the saved audio-fade edit; duration/source admission stays in Actor.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let ticks = json!({
        "type":"string", "pattern":"^(0|[1-9][0-9]*)$", "maxLength":19,
        "description":"Required nonnegative canonical signed-i64 tick string. Each fade must fit the current positive clip duration; the service checks the exact integer bounds. Opposing sums may exceed duration and the existing DSP fits them proportionally. No floats or clamping."
    });
    edit["properties"]["fade_in"] = ticks.clone();
    edit["properties"]["fade_out"] = ticks.clone();
    edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions")
        .push(json!({
            "if":{"properties":{"edit":{"const":"set_clip_fades"}},"required":["edit"]},
            "then":{"required":["edit","clip","fade_in","fade_out"],
                "properties":{"edit":{"const":"set_clip_fades"},
                    "clip":super::unsigned_schema(),"fade_in":ticks.clone(),"fade_out":ticks},
                "additionalProperties":false}
        }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows include optional audio_fades with required fade_in/fade_out canonical signed decimal tick strings. New rows always expose the two raw stored values, including negative or oversized legacy values on any clip; old omission is unavailable. These are not fitted DSP lengths, source validation or edit permission. set_clip_fades is an edit_batch operation requiring clip, fade_in and fade_out strings. Each requested fade is nonnegative and at most the current positive clip duration; opposing sums may exceed duration, matching the independent Properties controls and unchanged proportional DSP fitting. One unique unlocked CURRENT-focused has-audio clip is required, including equality. It writes only the two fade fields, retaining volume/envelope keys, effects, pitch, source/stream/time/sync and other state. Explicit valid replacement can repair legacy fades. Admitted equal pairs retain history/async authority; actual changes use existing atomic rollback, one Undo, fresh reference/owner/live/pending/locks, exact retry receipts and changed notifications. Non-root edits require the existing unchanged Root-wrapper fixed point. No source probe, partner expansion, new curve or output/path permission is introduced."
    ));
}
