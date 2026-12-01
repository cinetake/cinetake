//! Explicit saved artwork addresses; old shared RGB/RGBA rules remain intact.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    let index = super::unsigned_schema();
    for (tag, required, properties) in [
        (
            "set_artwork_paint",
            json!([
                "edit",
                "clip",
                "layer_index",
                "shape_index",
                "stroke",
                "color"
            ]),
            json!({"edit":{"const":"set_artwork_paint"},"clip":clip,"layer_index":index,"shape_index":index,"stroke":{"type":"boolean"},"color":super::rgba_schema()}),
        ),
        (
            "reset_artwork_paint",
            json!(["edit", "clip", "layer_index", "shape_index", "stroke"]),
            json!({"edit":{"const":"reset_artwork_paint"},"clip":clip,"layer_index":index,"shape_index":index,"stroke":{"type":"boolean"}}),
        ),
    ] {
        edit["allOf"].as_array_mut().expect("edit conditions").push(json!({"if":{"properties":{"edit":{"const":tag}},"required":["edit"]},"then":{"required":required,"properties":properties,"additionalProperties":false}}));
    }
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} set_artwork_paint requires ONLY clip,layer_index,shape_index,stroke,color; reset_artwork_paint the same address without color. clip is a positive canonical unsigned64 decimal STRING; layer_index/shape_index are canonical unsigned64 decimal STRINGs for exact zero-based SAVED arrays, never flattened ordinals. SVG layer_index must0; Lottie names its explicit saved layer and shape. stroke is a required Boolean (false fill,true stroke). Set color is exactly4 integerRGBA bytes0..255, including alpha. One unique existing CURRENT-focus SVG/Lottie clip, unlocked local/ancestor tracks and an existing addressed solid fill/stroke are required. Missing layer/shape/paint is NotFound; unsupported source/nonzero SVG layer/gradient-owned paint refuses. SVG gradient slots use separate gradient-stop UI and are never reset/replaced by these commands. Only SvgPaint.override_color changes; chosen color equal to the saved original normalizes to None exactly as PaintTarget UI, and reset sets None. No paint/geometry creation, gradient/import/file/path access, source parsing/replacement or authored Lottie RGB/opacity/transform animation reset occurs. Reset restores authored animated RGB sampling; paint opacity and all key/source clocks, other layers/shapes/styles/audio/partners/selection/view/settings stay exact. Shared owner/ref/Busy/live/pending/fixed-point/atomic rollback/one Undo/retry/notify guards precede equality. Complete pure artwork-paint slot equality preserves history/async custody for equal/net no-ops despite unrelated legacy NaN/signed zero. Results identify clip only. Existing RGB3/RGBA4 global union and every old closed color rule remain unchanged. No model/renderer/project-schema/dependency/resource/device authority is added."
    ));
}

#[cfg(test)]
#[path = "artwork_paint/tests.rs"]
mod tests;
