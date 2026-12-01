//! Closed matte inputs; distinct names preserve all existing shared schemas.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let mut id = super::unsigned_schema();
    id["pattern"] = json!("^[1-9][0-9]*$");
    for (tag, fields, required) in [
        (
            "set_clip_track_matte",
            json!({"edit":{"const":"set_clip_track_matte"},"clip":id,"matte_track":id,"matte_mode":{"type":"string","enum":["alpha","alpha_inverted","luma","luma_inverted"]}}),
            vec!["edit", "clip", "matte_track", "matte_mode"],
        ),
        (
            "clear_clip_matte",
            json!({"edit":{"const":"clear_clip_matte"},"clip":id}),
            vec!["edit", "clip"],
        ),
    ] {
        edit["allOf"].as_array_mut().expect("edit conditions").push(json!({"if":{"properties":{"edit":{"const":tag}},"required":["edit"]},"then":{"required":required,"properties":fields,"additionalProperties":false}}));
    }
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} set_clip_track_matte requires ONLY clip,matte_track,matte_mode; clear_clip_matte requires ONLY clip. IDs are positive canonical unsigned64 decimal STRINGs, and mode is strict alpha/alpha_inverted/luma/luma_inverted. One unique CURRENT-focus has_video target resolves locally with local/ancestor locks. Set resolves exactly one CURRENT-focus saved TrackId, never a row ordinal/global/child fallback, and refuses its own containing track as the UI does. A source track may be hidden/locked/empty: it is read-only and no source readiness/visibility requirement is invented. Actual timed_layout is unrelated and remains exactly stored. Only target.effects.matte changes, without partner expansion, media/path lookup, source/file access, clocks, other FX/audio/selection/view/settings changes. Clear removes either Track or Media matte, including dangling source IDs, without resolution; None clear is guarded no-op. Existing renderer cycles/missing-source coverage and inversion semantics remain unchanged, with no new graph validation. Strong owner/ref/Busy/live/pending/fixed-point/atomic rollback/one Undo/retry/notify guards precede equality. Pure matte-family batches compare complete saved Option<Matte> enum state after all guards, protecting history/async custody for equal/net no-ops despite unrelated legacy NaN. Both results identify only clip. Shared ClipMatteMode maps directly to model modes; no new grants/resources/model/renderer policy."
    ));
}

#[cfg(test)]
#[path = "clip_matte/tests.rs"]
mod tests;
