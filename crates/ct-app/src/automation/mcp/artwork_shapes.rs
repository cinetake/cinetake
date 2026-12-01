//! Closed raw artwork layer/shape pages without widening older shared fields.
use super::protocol;
use serde_json::{Value, json};

pub(super) fn extend(tool: &mut Value) {
    let document = tool["inputSchema"]["properties"]["document"]["anyOf"][1].clone();
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let properties = command["properties"]
        .as_object_mut()
        .expect("command properties");
    for field in ["clip", "layer_index", "offset"] {
        properties
            .entry(field)
            .or_insert_with(super::unsigned_schema);
    }
    properties
        .entry("limit")
        .or_insert_with(|| json!({"type":"integer","minimum":1,"maximum":protocol::MAX_PAGE}));
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    command.as_object_mut().expect("command schema").entry("allOf")
        .or_insert_with(||json!([])).as_array_mut().expect("command conditions").push(json!({
            "if":{"properties":{"command":{"const":"inspect_artwork_shapes"}},"required":["command"]},
            "then":{"required":["command","clip","layer_index","offset","limit"],"additionalProperties":false,
                "properties":{"command":{"const":"inspect_artwork_shapes"},"clip":clip,
                    "layer_index":super::unsigned_schema(),"offset":super::unsigned_schema(),
                    "limit":{"type":"integer","minimum":1,"maximum":protocol::MAX_PAGE}}}
        }));
    tool["inputSchema"].as_object_mut().expect("input schema").entry("allOf")
        .or_insert_with(||json!([])).as_array_mut().expect("input conditions").push(json!({
            "if":{"properties":{"command":{"properties":{"command":{"const":"inspect_artwork_shapes"}},"required":["command"]}},"required":["command"]},
            "then":{"required":["document"],"properties":{"document":document}}
        }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} inspect_artwork_shapes requires the latest nonnull current DocumentRef, positive canonical saved clip STRING, canonical unsigned layer_index/offset STRINGs and integer limit1..64. It resolves one unique containing clip only in CURRENT focus. SVG has exactly one addressed layer0; Lottie selects its exact saved layer. Missing clip/non-artwork/layer returns NotFound; duplicate focused clip IDs InvalidEdit. artwork_shapes_info returns strict inspection{{document,clip,layer_count,layer_index,shape_count,shapes,next_offset}}, with required nullable next_offset. Each saved-order row has absolute shape_index and REQUIRED nullable fill/stroke. A present paint has original:[u8;4], REQUIRED nullable override_color:[u8;4], and literal has_gradient bool from saved gradient-index presence without following/validating it. These are RAW STORED defaults/overrides, not sampled animated colors, final opacity, validity/renderability/readiness or edit authority. Absent paint is explicit null, not an omitted field. At most64 shape slots are read from the selected slice; no whole vector/geometry/gradient/paint-track clone or traversal, source text, names or files. Empty layers return empty shapes; huge offsets return empty shapes and null next_offset with checked index/offset arithmetic. Busy/locked/pending/live reads retain strong owner/ref/focus/epoch/revision and exact retry receipts without changing history, views/selection, previews, ownership, sources, files, jobs or devices. Existing summaries and message/ledger limits stay unchanged."
    ));
}

#[cfg(test)]
#[path = "artwork_shapes/tests.rs"]
mod tests;
