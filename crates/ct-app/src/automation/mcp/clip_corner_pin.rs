//! Closed static-pin edit branches, separate from rounded picture corners.
use serde_json::{Value, json};

fn coordinate() -> Value {
    json!({
        "type":"string",
        "pattern":"^(?:0|[1-9][0-9]{0,5}|[12][0-9]{6}|3000000|-[1-9][0-9]{0,5}|-1[0-9]{6}|-2000000)$",
        "maxLength":8,
        "description":"Required canonical signed integer PPM -2000000..3000000. Stored with ordinary f32(ppm)/1000000 conversion; no floating input, clamp or geometric validity promise."
    })
}

fn corners() -> Value {
    json!({
        "type":"array","minItems":4,"maxItems":4,
        "description":"Exactly four points in top-left, top-right, bottom-right, bottom-left order, in unit-square coordinates.",
        "items":{"type":"object","required":["x_ppm","y_ppm"],"additionalProperties":false,
            "properties":{"x_ppm":coordinate(),"y_ppm":coordinate()}}
    })
}

pub(super) fn extend(edit: &mut Value) {
    edit["properties"]["corners"] = corners();
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({
        "if":{"properties":{"edit":{"const":"set_clip_corner_pin"}},"required":["edit"]},
        "then":{"required":["edit","clip","corners"],"properties":{
            "edit":{"const":"set_clip_corner_pin"},"clip":clip.clone(),"corners":corners()
        },"additionalProperties":false}
    }));
    conditions.push(json!({
        "if":{"properties":{"edit":{"const":"clear_clip_corner_pin"}},"required":["edit"]},
        "then":{"required":["edit","clip"],"properties":{
            "edit":{"const":"clear_clip_corner_pin"},"clip":clip
        },"additionalProperties":false}
    }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} set_clip_corner_pin takes positive canonical saved clip ID and required corners as EXACTLY FOUR CLOSED x_ppm/y_ppm objects in TL,TR,BR,BL order. Both coordinates are canonical signed integer strings -2000000..3000000, mapped by ordinary f32(ppm)/1000000 into unit-square corners. It creates an ordinary constant CornerPin when absent or replaces only an existing constant pin. ANY authored key on ANY corner refuses Set, even equal values; it never deletes authored curves. clear_clip_corner_pin takes only clip and explicitly removes only the pin, including malformed/animated legacy pins; an admitted absent Clear is a no-op. Both require one unique CURRENT-focused has_video picture clip, actual timed_layout absent after an explicit editor Detach, current strong owner/ref/focus, local/ancestor locks and existing Busy/live/pending/atomic rollback/one Undo/retry admission before equality. No automatic Detach, partner expansion or source lookup occurs. An admitted equal constant preserves saved zero signs; complete pure-pin batches compare saved slot bits before whole-project equality so unrelated legacy NaNs create no history or cancellation. All other clip/source/transform/layout/UI fields stay. No geometric validation, quad reordering or clamp is added: degenerate/nonconvex quads keep ordinary UI warnings and renderer refusal/invisibility policy. Inspect rows include optional corner_pin: state none or constant/custom with exactly four corners. Each corner reports required base_value as exact2 independently nullable canonical ClipPoseValue strings, key_count and required nullable first_key_time/last_key_time raw signed relative ticks from saved vector endpoints. Any stored key makes custom; no corner key contents or sampled value are exposed. Raw -0/out-of-domain finite bases remain literal and nonfinite components become null individually. Old missing outer corner_pin is unavailable, never inferred absent. Readback makes no curve/quad/render/readiness or write-permission promise. No renderer/model/schema/settings, source/device/output grant is changed."
    ));
}

#[cfg(test)]
#[path = "clip_corner_pin/tests.rs"]
mod tests;
