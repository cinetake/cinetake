//! Bounded accepted training read and containing-clip recipe response help only.
use serde_json::{Value, json};

pub(super) fn extend(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    command["properties"]["question_offset"] = super::unsigned_schema();
    command["properties"]["hotspot_offset"] = super::unsigned_schema();
    // Preserve the shared limit for all old commands; only this conditional is16.
    command
        .as_object_mut()
        .expect("command schema")
        .entry("allOf")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .expect("command conditions")
        .push(json!({
            "if":{"properties":{"command":{"const":"inspect_training"}},"required":["command"]},
            "then":{"required":["command","question_offset","hotspot_offset","limit"],"properties":{
                "command":{"const":"inspect_training"},
                "question_offset":super::unsigned_schema(),"hotspot_offset":super::unsigned_schema(),
                "limit":{"type":"integer","minimum":1,"maximum":super::protocol::MAX_TRAINING_PAGE}
            },"additionalProperties":false}
        }));
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = Value::String(format!(
        "{old} Each new Inspect clip row includes optional timed_layout: state none or recipe with raw role screen/camera, local_start and duration as canonical signed tick strings, and segment_count as a canonical unsigned string. Older missing is unknown. These are the containing clip's saved recipe-local fields only, not an effective/baked layout, matches/stale/validity or edit-permission inference. No keys, source size, partner, source lookup or recipe clone is exposed. inspect_training requires the fresh current DocumentRef, canonical unsigned question_offset and hotspot_offset, and integer limit1..16. It reads only accepted ROOT project training, even in child focus; returned document still records current focus. Root training times are absolute root-composition ticks, never recipe-local or rebased to the child. Questions and hotspots are independently paged, at most16 each, with raw counts and independent next offsets; offsets beyond the saved vector return empty. The training_inspection reply reports raw pass_percent, IDs, saved vector indices/times, questions with prompt/choices/correct/feedback, and hotspots with label/start/end/target/rect. This is authoring metadata including correct answers, not a learner-safe assessment API or runtime/attempt state. Every text is a literal UTF-8-safe prefix at most512bytes plus an explicit truncated flag, without parsing or ellipsis. At most8 choices are retained with raw choice_count and choices_truncated. Rect is raw contained-video x/y/w/h: finite with four canonical finite f64 strings, preserving -0/out-of-domain values, or invalid for a nonfinite member; it is not normalized, sampled or a render-readiness claim. The read performs no validation/export admission/source lookup or file I/O, and permits locked/busy/live/pending observations under normal strong-owner/fresh-ref/retry guards. It does not finish an operation or alter history, selection, playhead/range, jobs or document contents. No draft, learner state, mutator, path, source or device authority is added."
    ));
}
