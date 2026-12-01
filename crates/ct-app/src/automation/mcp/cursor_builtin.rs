//! Closed built-in inputs, separate from every existing shared shape property.
use serde_json::{Value, json};
pub(super) fn extend(edit: &mut Value) {
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    for (tag, required, properties) in [
        (
            "set_clip_cursor_builtin",
            json!(["edit", "clip", "cursor_shape"]),
            json!({"edit":{"const":"set_clip_cursor_builtin"},"clip":clip,"cursor_shape":{"type":"string","enum":["arrow","ring","crosshair"]}}),
        ),
        (
            "clear_clip_cursor_replacement",
            json!(["edit", "clip"]),
            json!({"edit":{"const":"clear_clip_cursor_replacement"},"clip":clip}),
        ),
    ] {
        edit["allOf"].as_array_mut().expect("edit conditions").push(json!({"if":{"properties":{"edit":{"const":tag}},"required":["edit"]},"then":{"required":required,"properties":properties,"additionalProperties":false}}));
    }
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} set_clip_cursor_builtin requires ONLY clip,cursor_shape; cursor_shape is strict arrow/ring/crosshair. clear_clip_cursor_replacement takes ONLY clip and restores Original/None, never writes custom path/hotspot. clip is one positive canonical unsigned64 decimal STRING resolving uniquely in CURRENT focus. Saved source must be Media with one unique positive media identity, valid declared bound GLOBAL video index, all audio/video indices unique, and its already-declared nonempty Project::cursor_path. No discovery/file/path read/decode/probe/readiness or new source authority. Local+ancestor locks, owner/ref/Busy/live/pending/keyboard/human-draft/fixed-point/atomic rollback/one Undo/retry/notify checks precede equality. Only replacement option changes; Clear can recover an invalid old custom image/hotspot without validating or reading it. Other cursor scalars/path edits/source clocks/audio/partners/view/settings remain exact; no new finite rule for unrelated saved scalars. Complete pure Set/Clear replacement-slot comparison uses custom hotspot bits and path equality without I/O, so equal/net no-ops retain history/async custody despite unrelated NaN. Inspect rows add optional cursor_replacement: kind:none, kind:builtin with strict shape, or kind:custom with REQUIRED exact2 hotspot values as independently nullable canonical finite f32 strings; nonfinite null, finite legacy out-of-domain/-0 retained. New rows populate it, older missing outer remains unknown. No paths/names returned; raw replacement never confers source/render readiness or edit permission. Results identify clip only. Existing shared shape enums/old operation bounds remain unchanged; no renderer/model/project schema/dependency/device grant added."
    ));
}
#[cfg(test)]
#[path = "cursor_builtin/tests.rs"]
mod tests;
