//! Closed mode-only branch without widening existing source/mode properties.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    edit["allOf"].as_array_mut().expect("edit conditions").push(json!({
        "if":{"properties":{"edit":{"const":"set_clip_matte_mode"}},"required":["edit"]},
        "then":{"required":["edit","clip","matte_mode"],"properties":{
            "edit":{"const":"set_clip_matte_mode"},"clip":clip,
            "matte_mode":{"type":"string","enum":["alpha","alpha_inverted","luma","luma_inverted"]}},"additionalProperties":false}}));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} set_clip_matte_mode requires ONLY clip,matte_mode. clip is a positive canonical unsigned64 decimal STRING resolving one unique CURRENT-focus has_video clip with local and ancestor tracks unlocked. matte_mode is strict alpha/alpha_inverted/luma/luma_inverted, using shared ClipMatteMode. An EXISTING saved matte is required; None is NotFound, never creation/default/source replacement. Only saved mode changes. The exact Track OR Media source enum and ID remain, including zero/max/dangling references or media whose import authority expired. This does not requalify, resolve, open or probe source/media/track/file/path readiness or require current source availability, visibility, locks or a grant. Actual timed_layout, source clocks, other effects/audio, partners, selection/view/settings and all other data remain exact. Normal shared owner/ref/Busy/live/pending/fixed-point/atomic rollback/one Undo/retry/changed notification checks precede equality. Complete mode-only matte-slot enum comparison preserves history and async custody for equal/net no-ops despite unrelated legacy NaN or signed zero. Result identifies clip only. No new source authority, graph policy, renderer or project schema is introduced."
    ));
}

#[cfg(test)]
#[path = "matte_mode/tests.rs"]
mod tests;
