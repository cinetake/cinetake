//! Cursor-prefixed radius keeps decoration and unrelated effect schemas intact.
use serde_json::{Value, json};
pub(super) fn extend(edit: &mut Value) {
    let radius =
        json!({"type":"string","pattern":"^(?:[2-9][0-9]{4}|[1-3][0-9]{5}|400000)$","maxLength":6});
    let zoom = json!({"type":"string","pattern":"^(?:1[2-9][0-9]{5}|[2-5][0-9]{6}|6000000)$","maxLength":7});
    let properties = edit["properties"]
        .as_object_mut()
        .expect("existing edit properties");
    // Exact Decorations union fallback; never replace a supplied shared rule.
    properties.entry("cursor_radius_millipixels").or_insert_with(||json!({"type":"string","pattern":"^(?:[89][0-9]{3}|[1-9][0-9]{4}|[1-5][0-9]{5}|600000)$","maxLength":6,
        "description":"Required canonical integer millipixel STRING 8000..600000; typed service checks numeric bounds before ordinary f32/1000 conversion."}));
    properties.entry("zoom_ppm").or_insert_with(|| zoom.clone());
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({"if":{"properties":{"edit":{"const":"set_clip_cursor_magnify"}},"required":["edit"]},"then":{
        "required":["edit","clip","cursor_radius_millipixels","zoom_ppm"],"properties":{"edit":{"const":"set_clip_cursor_magnify"},"clip":clip.clone(),"cursor_radius_millipixels":radius,"zoom_ppm":zoom},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"clear_clip_cursor_magnify"}},"required":["edit"]},"then":{
        "required":["edit","clip"],"properties":{"edit":{"const":"clear_clip_cursor_magnify"},"clip":clip},"additionalProperties":false}}));
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} set_clip_cursor_magnify requires ONLY clip,cursor_radius_millipixels20000..400000,zoom_ppm1200000..6000000 as canonical unsigned decimal STRINGs; ordinary f32(integer)/1000 recorded pixels and /1000000 zoom replace only CursorEffects.magnify. clear_clip_cursor_magnify takes only clip and removes only that slot, including malformed old named-slot values, without changing other cursor effects/source/curves. The existing cursor-controls target predicate is unchanged: unique unlocked current-focus bound Media primary-video/screen cursor declaration and finite old scale/smoothing, no file/path probe/read/discovery/decoding or data permission. Existing owner/ref/focus/locks/Busy/live/pending/atomic rollback/one Undo/retry apply. Guarded same values or absent Clear are true no-ops even with unrelated legacy NaN. Optional Inspect cursor_magnify is none or saved with BOTH required radius/zoom: canonical raw finite f32 strings including -0/out-of-UI values, null for nonfinite; older omission unavailable. Raw metadata is no data/readiness/render/edit authority. Shared cursor radius union and old scalar/decoration rules stay intact; no renderer, device, model/schema/settings/dependency or acquisition change."
    ));
}
