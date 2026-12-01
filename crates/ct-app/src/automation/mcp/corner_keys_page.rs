//! Strict explicit indexed corner pages; six-channel animation schemas stay exact.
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
    let index = json!({"type":"string","enum":["0","1","2","3"],"maxLength":1});
    properties.entry("corner_index").or_insert(index.clone());
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    command.as_object_mut().expect("command schema").entry("allOf")
        .or_insert_with(|| json!([])).as_array_mut().expect("command conditions").push(json!({
            "if":{"properties":{"command":{"const":"inspect_clip_corner_keys"}},"required":["command"]},
            "then":{"required":["command","clip","corner_index","offset","limit"],"properties":{
                "command":{"const":"inspect_clip_corner_keys"},"clip":clip,"corner_index":index,
                "offset":super::unsigned_schema(),"limit":{"type":"integer","minimum":1,"maximum":protocol::MAX_PAGE}
            },"additionalProperties":false}
        }));
    tool["inputSchema"].as_object_mut().expect("input schema").entry("allOf")
        .or_insert_with(|| json!([])).as_array_mut().expect("input conditions").push(json!({
            "if":{"properties":{"command":{"properties":{"command":{"const":"inspect_clip_corner_keys"}},"required":["command"]}},"required":["command"]},
            "then":{"required":["document"],"properties":{"document":document}}
        }));
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} inspect_clip_corner_keys requires a fresh nonnull current DocumentRef and required clip,corner_index,offset,limit. clip is a positive saved canonical unsigned decimal STRING, corner_index is a distinct canonical unsigned STRING0..3 (0 top-left,1 top-right,2 bottom-right,3 bottom-left), offset a canonical unsigned STRING and limit an integer1..64. It resolves one unique containing clip in the CURRENT focused timeline, without child/global search or source/quad validation; missing clip or absent corner pin is NotFound and duplicate clip IDs refuse. clip_corner_keys_info returns inspection{{document,clip,corner_index,key_count,base_value,keys,next_offset}}. base_value and each key value are required exact two-entry arrays, each component independently nullable canonical ClipPoseValue finite-f32 text, preserving -0 and finite out-of-domain values; nonfinite components are explicit null. Keys retain saved vector order, exact signed clip-local ticks (including negative, duplicate or unusual clocks) and raw easing; no sorting, sampling, normalization or curve-validity inference occurs. Follow required nullable next_offset with fresh current references to read EVERY key beyond64; huge offsets return empty keys and null next_offset under checked arithmetic. Existing corner-pin slot summaries and the exact six AnimationChannel choices stay unchanged. Busy, local/ancestor locks, open live edits and pending work remain readable with unchanged strong owner/ref/epoch/revision/focus and exact retry semantics. No history, UI/view/selection, source/file, worker/job/device action, source availability or write-permission claim is introduced."
    ));
}
#[cfg(test)]
#[path = "corner_keys_page/tests.rs"]
mod tests;
