//! Closed read-only key-page command; shared channel/time schemas stay unchanged.
use super::protocol;
use serde_json::{Value, json};

fn animation_channel() -> Value {
    json!({"type":"string","enum":["position","scale","rotation","opacity","crop","audio_gain"]})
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
    properties.insert("animation_channel".into(), animation_channel());
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    command
        .as_object_mut()
        .expect("command schema")
        .entry("allOf")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .expect("command conditions")
        .push(json!({
            "if":{"properties":{"command":{"const":"inspect_clip_keys"}},"required":["command"]},
            "then":{"required":["command","clip","animation_channel","offset","limit"],"properties":{
                "command":{"const":"inspect_clip_keys"},"clip":clip,"animation_channel":animation_channel(),
                "offset":super::unsigned_schema(),"limit":{"type":"integer","minimum":1,"maximum":protocol::MAX_PAGE}
            },"additionalProperties":false}
        }));
    tool["inputSchema"]
        .as_object_mut()
        .expect("input schema")
        .entry("allOf")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .expect("input conditions")
        .push(json!({
            "if":{"properties":{"command":{"properties":{"command":{"const":"inspect_clip_keys"}},"required":["command"]}},"required":["command"]},
            "then":{"required":["document"],"properties":{"document":document}}
        }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} inspect_clip_keys requires the latest current DocumentRef, positive canonical saved clip ID STRING, animation_channel exactly position/scale/rotation/opacity/crop/audio_gain, canonical unsigned offset STRING and integer limit1..64. It resolves one unique containing clip in the CURRENT focused timeline only, never children or a global search. clip_keys_info returns inspection with document,clip,animation_channel,complete raw key_count,exact saved base_value,keys,next_offset. Keys retain saved vector order, raw signed clip-relative time ticks and raw easing. base_value and each key value are tagged kind scalar (required nullable value), position (required exact2 independently nullable value array) or crop (required independently nullable left,top,right,bottom). Every finite component is canonical ClipPoseValue f32 text retaining -0 and out-of-domain values; a nonfinite component is explicit null without hiding other components. Position is saved canvas-center offset in canvas pixels, scale a factor, rotation clockwise degrees, crop left/top/right/bottom source fractions, opacity a fraction and audio_gain a linear factor. Follow next_offset with a fresh current reference to read every saved key; a huge offset yields an empty page and null next_offset. Busy/locked/live/pending read access retains strong-owner/current-focus/epoch/revision/retry guards. No curve validation, sorting, normalization, sampling, duration/source readiness or write-permission claim occurs. No live-edit completion, preview, UI/history, source, file, job or device action is performed."
    ));
}

#[cfg(test)]
#[path = "clip_keys/tests.rs"]
mod tests;
