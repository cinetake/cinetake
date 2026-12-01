//! Approved imported media matte source; one shared strict mode enum dependency.
use serde_json::{Value, json};
pub(super) fn extend(tool: &mut Value) {
    let document = tool["inputSchema"]["properties"]["document"]["anyOf"][1].clone();
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let mut id = super::unsigned_schema();
    id["pattern"] = json!("^[1-9][0-9]*$");
    command.as_object_mut().expect("command schema").entry("allOf").or_insert_with(||json!([])).as_array_mut().expect("command conditions").push(json!({
        "if":{"properties":{"command":{"const":"matte_from_media"}},"required":["command"]},
        "then":{"required":["command","clip","media","matte_mode"],"properties":{"command":{"const":"matte_from_media"},"clip":id,"media":id,
            "matte_mode":{"type":"string","enum":["alpha","alpha_inverted","luma","luma_inverted"]}},"additionalProperties":false}
    }));
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} matte_from_media is a separate ROOT-only command requiring clip/media as positive canonical unsigned decimal STRINGS and matte_mode exactly alpha/alpha_inverted/luma/luma_inverted, plus a fresh nonnull DocumentRef. It uses the SAME shared ClipMatteMode as track mattes. Source must be an actual successful current-session approved media_import through existing Choose Media/Review/Approve, still matching one unique root MediaItem by strong owner/instance/epoch/path/info/cursor. No saved-catalogue/Ready/probed-only/arbitrary-library fallback. Source needs exactly one valid positive-dimension GLOBAL video descriptor, no cursor, and ordinary still metadata or positive moving duration. Audio may exist and is unused. No multivideo/default-stream guess, proxy/source reinterpretation or source/path/grant/selection override. The target is one unique positive-duration has_video clip on an unlocked root track; no child/global target fallback. Strong owner/ref/idle/live/pending/keyboard/open-human-format-draft and source Stamp checks precede equality and repeat before/inside the normal atomic transaction. Only target.effects.matte becomes Some(Media(approved.id),mode); timed_layout, partners, source/audio/time/geometry/view and all other fields stay. No file/probe/decode or acquisition occurs in this command. Existing engine media mattes use the RECEIVING clip's ORIGINAL source clock including source_in/speed and existing source-duration clamp; this API does not reset/reimplement that clock or change renderer policy. Exact complete matte enum equality is a guarded no-op despite unrelated NaN, preserving history/async custody. ClipMatteSet returns document,clip,changed only. One Undo/Redo, rollback and exact retry after Undo remain; fresh source import authority expires on Undo. Existing resource pins/Input connector and normal change notifications stay unchanged."
    ));
    tool["inputSchema"].as_object_mut().expect("input schema").entry("allOf").or_insert_with(||json!([])).as_array_mut().expect("input conditions").push(json!({
        "if":{"properties":{"command":{"properties":{"command":{"const":"matte_from_media"}},"required":["command"]}},"required":["command"]},
        "then":{"required":["document"],"properties":{"document":document}}
    }));
}
#[cfg(test)]
#[path = "media_matte/tests.rs"]
mod tests;
