//! Approved successful still-image import only; no new path or grant command.
use serde_json::{Value, json};
pub(super) fn extend(tool: &mut Value) {
    let document = tool["inputSchema"]["properties"]["document"]["anyOf"][1].clone();
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let mut media = super::unsigned_schema();
    media["pattern"] = json!("^[1-9][0-9]*$");
    command.as_object_mut().expect("command schema").entry("allOf").or_insert_with(||json!([])).as_array_mut().expect("command conditions").push(json!({
        "if":{"properties":{"command":{"const":"watermark_from_media"}},"required":["command"]},
        "then":{"required":["command","media"],"properties":{"command":{"const":"watermark_from_media"},"media":media},"additionalProperties":false}
    }));
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} watermark_from_media is a separate top-level command requiring only media, a positive canonical unsigned decimal-string MediaId, plus a fresh nonnull DocumentRef. Use the EXISTING Choose Media -> Review/Approve -> owned media_import job -> successful returned MediaId route. Only a current-session SUCCESSFUL import snapshot matching one unique current root source qualifies; saved/catalogue metadata, ready/probed-only records, fabricated IDs and arbitrary library fallback do not. The imported source must be still-image metadata with exactly one nonzero-dimension valid global video descriptor, no audio and no cursor. Original saved path/descriptor stay unchanged; no proxy or stream reinterpretation. The command performs NO file/probe/decode I/O and promises no codec/render availability. ROOT focus/every root track unlocked/strong owner/current ref/Busy/live/pending/open-human-format-draft/source ownership guards run before path equality and are rechecked around the atomic transaction. On an existing watermark only path changes, preserving enabled/anchor/all float bits exactly; if absent it creates ordinary Watermark::default with that approved path, matching saved UI semantics without calling a picker/probe. Equal admitted saved path is a true no-op preserving history/async custody, including unrelated legacy NaN. watermark_set returns only document and changed, no path. One Undo/Redo and exact retry receipts apply; after Undo a fresh command needs fresh import authority, while an exact old retry retains its receipt. Existing approved resource pins/lifetimes are unchanged. No new file grant/resource purpose/device/picker/preference path authority or automatic navigation/live-edit finish is introduced."
    ));
    tool["inputSchema"].as_object_mut().expect("input schema").entry("allOf").or_insert_with(||json!([])).as_array_mut().expect("input conditions").push(json!({
        "if":{"properties":{"command":{"properties":{"command":{"const":"watermark_from_media"}},"required":["command"]}},"required":["command"]},
        "then":{"required":["document"],"properties":{"document":document}}
    }));
}
#[cfg(test)]
#[path = "watermark_media/tests.rs"]
mod tests;
