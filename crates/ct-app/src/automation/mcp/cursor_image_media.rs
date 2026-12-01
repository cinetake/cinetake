//! One metadata-qualified successful import, no new path/worker/grant endpoint.
use serde_json::{Value, json};
pub(super) fn extend(tool: &mut Value) {
    let document = tool["inputSchema"]["properties"]["document"]["anyOf"][1].clone();
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let mut id = super::unsigned_schema();
    id["pattern"] = json!("^[1-9][0-9]*$");
    command.as_object_mut().expect("command schema").entry("allOf").or_insert_with(||json!([])).as_array_mut().expect("command conditions").push(json!({"if":{"properties":{"command":{"const":"cursor_image_from_media"}},"required":["command"]},"then":{"required":["command","clip","media"],"properties":{"command":{"const":"cursor_image_from_media"},"clip":id,"media":id},"additionalProperties":false}}));
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} cursor_image_from_media is a separate command requiring positive canonical unsigned decimal-string clip/media and a current nonnull DocumentRef. Source must be a real successful current-session Choose Media/Review/Approve/media_import result, still uniquely matching retained owner/instance/epoch/path/info/cursor authority. No saved-only/forged/library/Ready fallback. Metadata must be still image, exactly one valid GLOBAL video/no audio/no cursor, file_size1..33554432 bytes, positive dimensions with product<=16777216, valid optional rate and png/webp/bmp/jpg/jpeg/tif/tiff suffix. No file/metadata/probe/decode/GPU I/O or new acquisition/picker/grant/worker occurs in this handler; eligibility does not guarantee decode/readiness and normal bounded renderer fallback remains. Target resolves uniquely in CURRENT focus with exactly existing cursor_builtin declared screen/video/cursor-path metadata qualification; no implicit selection/focus/partner expansion or sidecar discovery. Strong owner/ref/local+ancestor locks/Busy/live/pending/keyboard/human-format/custom-review/root-wrapper guards and repeated import/source checks precede equality. Only replacement becomes Custom(approved original path,normal[0,0]); each existing numerically zero custom hotspot axis keeps its old -0 bits. Same path with both zero axes is a guarded true no-op despite unrelated NaN, preserving history/async custody. Changed success uses one normal atomic Undo/root validation/notifications and retry; failure rolls back all. Exact retries after Undo reuse their receipt; fresh import authority expires on Undo. ClipCursorImageSet returns document,clip,changed only. Existing raw custom replacement readback stays path-free and unchanged. Other cursor effects/manual paths/recipe/source bytes/streams/clocks/audio/partners/UI/settings stay exact."
    ));
    tool["inputSchema"].as_object_mut().expect("input schema").entry("allOf").or_insert_with(||json!([])).as_array_mut().expect("input conditions").push(json!({"if":{"properties":{"command":{"properties":{"command":{"const":"cursor_image_from_media"}},"required":["command"]}},"required":["command"]},"then":{"required":["document"],"properties":{"document":document}}}));
}
#[cfg(test)]
#[path = "cursor_image_media/tests.rs"]
mod tests;
