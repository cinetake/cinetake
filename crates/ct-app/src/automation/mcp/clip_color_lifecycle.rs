//! Existing custom-color slot enable/disable/remove, never code or package import.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({
        "if":{"properties":{"edit":{"const":"set_clip_color_enabled"}},"required":["edit"]},
        "then":{"required":["edit","clip","enabled"],"properties":{
            "edit":{"const":"set_clip_color_enabled"},"clip":super::unsigned_schema(),
            "enabled":{"type":"boolean"}
        },"additionalProperties":false}
    }));
    conditions.push(json!({
        "if":{"properties":{"edit":{"const":"remove_clip_color_effect"}},"required":["edit"]},
        "then":{"required":["edit","clip"],"properties":{
            "edit":{"const":"remove_clip_color_effect"},"clip":super::unsigned_schema()
        },"additionalProperties":false}
    }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} set_clip_color_enabled and remove_clip_color_effect are explicit edit_batch operations on one unique CURRENT-focused supported Color or video-bound Media ClipId, with target/scope/ancestor locks checked even for equality or an absent slot. set_clip_color_enabled requires canonical saved clip plus actual boolean enabled (no string/numeric coercion), an existing entire CPU-model-valid effect, and changes only its enabled flag. Package/code/author/license/profile/declarations/parameter values stay. No shader compilation/readiness or import permission is implied. remove_clip_color_effect requires only clip and clears only effects.custom_color; an absent slot is a true admitted no-op. Removal deliberately does not validate the old slot so supported-source invalid saved effects can be removed, with normal Undo restoring their exact data/bits and unchanged save refusal if that restored data is invalid. Both preserve other clip/project/source/time/UI fields, use existing owner/ref/focus/Busy/live/pending/atomic rollback/one Undo/exact retry/changed notifications and non-root fixed-point guards. Equal admitted flags/absent removal create no history, cancellation or notifications. Inspect color_effect reports the saved enabled/parameter state or explicit none; older missing remains unknown. No arbitrary code/package/path, GPU job, source/device or output authority is added."
    ));
}
