//! Closed read-only complete behavior-vector page, separate from Inspect summary.
use super::protocol;
use serde_json::{Value, json};

pub(super) fn extend(tool: &mut Value) {
    let document = tool["inputSchema"]["properties"]["document"]["anyOf"][1].clone();
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let properties = command["properties"]
        .as_object_mut()
        .expect("command properties");
    properties
        .entry("clip")
        .or_insert_with(super::unsigned_schema);
    properties
        .entry("offset")
        .or_insert_with(super::unsigned_schema);
    properties
        .entry("limit")
        .or_insert_with(|| json!({"type":"integer","minimum":1,"maximum":protocol::MAX_PAGE}));
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    command.as_object_mut().expect("command schema")
        .entry("allOf").or_insert_with(||json!([])).as_array_mut().expect("command conditions")
        .push(json!({
            "if":{"properties":{"command":{"const":"inspect_clip_behaviors"}},"required":["command"]},
            "then":{"required":["command","clip","offset","limit"],"properties":{
                "command":{"const":"inspect_clip_behaviors"},"clip":clip,"offset":super::unsigned_schema(),
                "limit":{"type":"integer","minimum":1,"maximum":protocol::MAX_PAGE}
            },"additionalProperties":false}
        }));
    tool["inputSchema"].as_object_mut().expect("input schema")
        .entry("allOf").or_insert_with(||json!([])).as_array_mut().expect("input conditions")
        .push(json!({
            "if":{"properties":{"command":{"properties":{"command":{"const":"inspect_clip_behaviors"}},"required":["command"]}},"required":["command"]},
            "then":{"required":["document"],"properties":{"document":document}}
        }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} inspect_clip_behaviors requires the latest nonnull current DocumentRef, positive canonical saved clip U64 STRING, canonical unsigned offset STRING and integer limit1..64. It resolves one unique containing clip in the CURRENT focused timeline, never a child/global/kind search. clip_behaviors_info returns inspection with document,clip,total_count,rows and required nullable next_offset. Follow next_offset to read every saved row beyond the unchanged first32 ClipInfo.behaviors summary. Rows reuse exact raw ClipBehaviorInfo: absolute zero-based STORED index, strict kind/phase, required independently nullable amount/cycles and progress with required nullable saved base value, complete key_count and nullable first_key/last_key raw signed clip-relative ticks. Finite f32 text is canonical and retains -0/out-of-domain values; nonfinite is explicit null. First/last refer to stored endpoints, not extrema. No behavior means no rows; huge offsets return an empty page and null next_offset. At most64 rows are projected in stored order, without sorting/sampling/normalization, full progress traversal or added curve validation. Current strong owner/ref/focus/epoch/revision and exact retry rules remain; busy/locked/live/pending reads are allowed without finishing work. No duration/picture/source readiness or permission assertion, history/UI/preview/source/file/job/device action is added. The existing bounded ClipInfo summary and all edit policies stay unchanged."
    ));
}

#[cfg(test)]
#[path = "behavior_pages/tests.rs"]
mod tests;
