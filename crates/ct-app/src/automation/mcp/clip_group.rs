//! Add read-response help only; no new tool, command or input schema.
use serde_json::Value;

pub(super) fn extend(tool: &mut Value) {
    let description = &mut tool["inputSchema"]["properties"]["command"]["description"];
    if let Some(old) = description.as_str() {
        *description = Value::String(format!(
            "{old} Each new Inspect clip row includes optional group: state not_group or group with direct track_count/clip_count, required-nullable raw canvas_override ([u32,u32] or null), and timeline_end using the existing checked known/invalid last-per-track/caption end policy. Older missing group is unavailable, not proof of not_group. Counts do not expand nested clips or return nested IDs; raw zero/unusual canvas values stay literal. The metadata does not establish valid Group ancestry, renderability, free space, source permission or placement admission. It reads only requested rows and does not normalize wrappers, traverse sources/files or change model/history/UI/live edits."
        ));
    }
}
