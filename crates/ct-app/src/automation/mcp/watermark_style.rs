//! Bounded scalar style for an existing saved watermark; no resource authority.
use serde_json::{Value, json};
pub(super) fn extend(edit: &mut Value) {
    let unit = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,5}|1000000)$","maxLength":7});
    edit["allOf"].as_array_mut().expect("edit conditions").push(json!({
        "if":{"properties":{"edit":{"const":"set_watermark_style"}},"required":["edit"]},
        "then":{"required":["edit","size_ppm","opacity_ppm","margin_millipixels"],"properties":{
            "edit":{"const":"set_watermark_style"},
            "size_ppm":{"type":"string","pattern":"^(?:[2-9][0-9]{4}|[1-5][0-9]{5}|600000)$","maxLength":6},
            "opacity_ppm":unit,"margin_millipixels":unit},"additionalProperties":false}
    }));
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} set_watermark_style requires size_ppm,opacity_ppm,margin_millipixels as canonical unsigned decimal STRINGS. Bounds match existing Project Properties: size20000..600000 (2..60% canvas width), opacity0..1000000 (0..100%), margin0..1000000 millipixels (0..1000 canvas pixels), checked before ordinary f32(ppm)/1000000 or margin/1000 conversion. All values required; no float, clamp or default. An EXISTING saved root watermark is required (otherwise NotFound), including a disabled or unavailable image; no watermark creation, image/path selection, anchor/state/removal/read/probe or file access. ROOT focus/every ROOT track unlocked and owner/ref/Busy/live/pending/open-human-format-draft guards run before equality, with transaction lock recheck. Equal scalar values retain stored bits including opacity/margin -0 independently; untouched path/anchor/enabled and all other project/source/settings/UI data stay exact. Pure style batches compare complete admitted watermark slot bits before Project equality, preserving equal/net-no-op history/async custody despite unrelated legacy NaN. Normal atomic rollback, one Undo, stale refs, exact retries and change notifications apply. This adds no file/device/grant, watermark image acquisition or app preference authority."
    ));
}
#[cfg(test)]
#[path = "watermark_style/tests.rs"]
mod tests;
