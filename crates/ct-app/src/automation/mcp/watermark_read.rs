//! Describe the raw ROOT summary on the existing Inspect route; inputs stay exact.
use serde_json::{Value, json};

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} Inspect also returns optional watermark metadata for the saved ROOT project watermark, even in child focus and while busy/locked/live/pending. New replies always include watermark: kind:none means no saved slot; kind:saved requires enabled boolean, strict anchor top_left/top_right/bottom_left/bottom_right/center, required independently nullable size/opacity/margin canonical ClipPoseValue finite-f32 STRINGs and path_present boolean. An older missing outer watermark is unavailable, never inferred absent, disabled or default. Saved disabled settings remain saved. Finite values retain exact raw -0/out-of-domain text; nonfinite scalars are explicit null, without normalization/clamp/defaults. Size is the saved canvas-width fraction, opacity the saved fraction and margin saved canvas pixels, not effective rendered geometry. path_present means ONLY the saved path string is nonempty (whitespace and missing paths still present), never exists/accessible/decoded/hash/ready/approved. No path, filename/name, source lookup or filesystem access is returned or performed. Anchor/scalars give no render/readiness or edit-permission promise. Canvas and frame-rate meanings remain unchanged; existing strong owner/ref/focus/retry admission remains. This read changes no model/history/views/selection/playhead/range/previews, ownership, files, jobs, settings or devices, and grants no resource/source/output permission."
    ));
}
