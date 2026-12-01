//! Existing accepted custom-color values only; no package or shader authoring.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let parameter =
        json!({"type":"string","pattern":"^[A-Za-z_][A-Za-z0-9_-]{0,31}$","maxLength":32});
    let value = json!({
        "type":"string","pattern":"^-?(?:0|1|2|[01]\\.[0-9]*[1-9])$","maxLength":64,
        "description":"Required exact canonical finite f32::to_string spelling in -2..2 and inside the current declaration's range. No numeric JSON/coercion, exponent or rounding. Shared ClipPoseValue decoding is authoritative for representability/canonical spelling, including -0."
    });
    edit["properties"]["parameter"] = parameter.clone();
    edit["properties"]["value"] = value.clone();
    edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions")
        .push(json!({
            "if":{"properties":{"edit":{"const":"set_clip_color_parameter"}},"required":["edit"]},
            "then":{"required":["edit","clip","parameter","value"],"properties":{
                "edit":{"const":"set_clip_color_parameter"},"clip":super::unsigned_schema(),
                "parameter":parameter,"value":value
            },"additionalProperties":false}
        }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows include optional color_effect: none or parameters with raw enabled, declared_count/value_count, at most4 declaration-order items and items_truncated. Every item has saved index, id/label UTF-8-safe text prefixes (32/128bytes) with truncated flags, finite min/default/max canonical f32 strings or invalid range, and finite canonical value, invalid or missing; missing never invents a default. Older missing color_effect is unknown. This bounded saved observation performs no package/shader validation, compilation or source lookup and exposes no expression, author/license or paths. set_clip_color_parameter is an edit_batch operation requiring canonical saved clip, exact stable parameter ID (1..32ASCII; first letter/underscore then letters/digits/underscore/hyphen), and exact canonical finite f32 STRING value in -2..2 and the CURRENT declaration min..max. No floating JSON/coercion/clamp/default or ordinal/spare-uniform addressing. It resolves one unique CURRENT-focused unlocked clip, requires the existing supported Color or video-bound Media source and a valid existing effect with one unique matching declaration, even for equality. Only the corresponding saved values entry changes; package/code/metadata/declarations/enabled and every other clip/project/source field stay. A disabled valid slot stays disabled; this does not enable/import an effect or grant shader/file authority. Admitted equality preserves existing bits (including saved-0 versus input0), history and jobs. Existing owner/ref/focus/busy/live/pending/atomic rollback/one Undo/exact retry/changed notifications and non-root fixed-point guards remain. The existing renderer uniform path consumes these values; no new GPU/compile job, output path, source/device or package capability is introduced."
    ));
}
