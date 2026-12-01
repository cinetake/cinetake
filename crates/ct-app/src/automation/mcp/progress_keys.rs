//! Explicit closed behavior/path target, without widening existing target fields.
use super::protocol;
use serde_json::{Value, json};

fn target() -> Value {
    json!({"oneOf":[
        {"type":"object","required":["kind","index"],"additionalProperties":false,"properties":{
            "kind":{"const":"behavior"},"index":super::unsigned_schema()
        }},
        {"type":"object","required":["kind"],"additionalProperties":false,"properties":{
            "kind":{"const":"motion_path"}
        }}
    ]})
}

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
    properties.entry("target").or_insert_with(target);
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    command.as_object_mut().expect("command schema").entry("allOf")
        .or_insert_with(||json!([])).as_array_mut().expect("command conditions").push(json!({
            "if":{"properties":{"command":{"const":"inspect_clip_progress_keys"}},"required":["command"]},
            "then":{"required":["command","clip","target","offset","limit"],"additionalProperties":false,
                "properties":{"command":{"const":"inspect_clip_progress_keys"},"clip":clip,"target":target(),
                    "offset":super::unsigned_schema(),"limit":{"type":"integer","minimum":1,"maximum":protocol::MAX_PAGE}}}
        }));
    tool["inputSchema"].as_object_mut().expect("input schema").entry("allOf")
        .or_insert_with(||json!([])).as_array_mut().expect("input conditions").push(json!({
            "if":{"properties":{"command":{"properties":{"command":{"const":"inspect_clip_progress_keys"}},"required":["command"]}},"required":["command"]},
            "then":{"required":["document"],"properties":{"document":document}}
        }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} inspect_clip_progress_keys requires the latest nonnull current DocumentRef, positive canonical saved clip STRING, target, canonical unsigned offset STRING and integer limit1..64. Target is a CLOSED tagged object kind:behavior with required canonical U64 index STRING for an exact saved behavior row (including beyond32), or kind:motion_path with no other fields for an existing path, including Some(empty points). It resolves one unique containing clip only in CURRENT focus; missing clip/behavior row/path returns NotFound, duplicate focused IDs InvalidEdit. clip_progress_keys_info returns inspection{{document,clip,target,total_count,base_value,keys,next_offset}} with exact echoed target and required nullable base_value/next_offset. Each key has absolute saved vector index, raw signed clip-relative time STRING, required nullable value and saved easing. All finite base/key scalars are canonical ClipPoseValue f32 text retaining -0/out-of-domain values; nonfinite scalars are explicit null. Pages retain saved vector order without sampling/sorting/clamp/normalization or curve-validity/renderability/readiness/permission promise. No full curve or path-point clone/traversal occurs; at most64 requested keys are projected. Empty curves return saved base with no keys; huge offsets return empty keys and null next_offset; next uses checked arithmetic. Existing summaries and edit policies stay unchanged. Busy/locked/pending/live reads retain strong owner/ref/focus/epoch/revision and exact retry receipts without finishing work or changing history, views/selection, previews, ownership, sources, files, jobs or devices."
    ));
}

#[cfg(test)]
#[path = "progress_keys/tests.rs"]
mod tests;
