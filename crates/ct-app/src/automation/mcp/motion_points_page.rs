//! Closed complete motion-point pages; existing point setters and progress stay exact.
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
    command.as_object_mut().expect("command schema").entry("allOf")
        .or_insert_with(||json!([])).as_array_mut().expect("command conditions").push(json!({
            "if":{"properties":{"command":{"const":"inspect_clip_motion_points"}},"required":["command"]},
            "then":{"required":["command","clip","offset","limit"],"additionalProperties":false,
                "properties":{"command":{"const":"inspect_clip_motion_points"},"clip":clip,
                    "offset":super::unsigned_schema(),"limit":{"type":"integer","minimum":1,"maximum":protocol::MAX_PAGE}}}
        }));
    tool["inputSchema"].as_object_mut().expect("input schema").entry("allOf")
        .or_insert_with(||json!([])).as_array_mut().expect("input conditions").push(json!({
            "if":{"properties":{"command":{"properties":{"command":{"const":"inspect_clip_motion_points"}},"required":["command"]}},"required":["command"]},
            "then":{"required":["document"],"properties":{"document":document}}
        }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} inspect_clip_motion_points requires the latest nonnull current DocumentRef, positive canonical saved clip U64 STRING, canonical unsigned offset STRING and integer limit1..64. It resolves one unique containing clip only in CURRENT focus, never global/child fallback. Missing clip/path is NotFound; duplicate focused clip IDs InvalidEdit. Some(empty path) is a valid empty page. clip_motion_points_info returns strict inspection{{document,clip,total_count,points,next_offset}} with required nullable next_offset. Each point row is CLOSED {{index,point}}: absolute saved vector index as canonical U64 STRING and required exact two-entry x/y array using the existing independently nullable ClipPoseValue finite-f32 text representation. Nonfinite axes are null individually; -0 and finite out-of-domain coordinates remain literal. These are saved canvas-center-offset geometry coordinates, not sampled/world/render positions. At most64 requested stored-order points are borrowed/projected, with checked absolute-index/next-offset arithmetic; huge offsets return empty points and null next_offset. No full vector clone/traversal, progress read/clone/output, sampling/sorting/clamp/normalization, picture/duration/geometry/curve/source-readiness validation or renderability/edit-permission promise occurs. Existing first64 motion_path summary, setters/progress query, source helpers, adaptive row limits and reply budgets remain unchanged. Busy/locked/pending/live reads retain current strong-owner/ref/focus/epoch/revision and exact retry semantics without finishing work or changing model/history, UI/views/selection/playhead/range/previews, ownership, files/jobs/devices or grants."
    ));
}

#[cfg(test)]
#[path = "motion_points_page/tests.rs"]
mod tests;
