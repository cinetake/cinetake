//! Close only the constant-crop edit; the service remains the admission authority.
use serde_json::{Value, json};

use super::protocol;

pub(super) fn extend(edit: &mut Value) {
    let edge = json!({
        "type":"string", "pattern":"^(?:0|[1-9][0-9]{0,4}|[1-8][0-9]{5}|9[0-4][0-9]{4}|950000)$",
        "maxLength":6,
        "description":format!(
            "Required canonical integer PPM0..{}. Opposing left+right and top+bottom sums must each be <={}; the service checks the complete tuple before f32 conversion. No float arguments or clamping. Stored fractions use f32(ppm)/{} and can quantize.",
            protocol::MAX_CLIP_CROP_PPM, protocol::MAX_CLIP_CROP_SUM_PPM,
            protocol::CLIP_CROP_PPM_DENOMINATOR
        )
    });
    for name in ["left_ppm", "top_ppm", "right_ppm", "bottom_ppm"] {
        edit["properties"][name] = edge.clone();
    }
    edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions")
        .push(json!({
            "if":{"properties":{"edit":{"const":"set_clip_crop"}},"required":["edit"]},
            "then":{"required":["edit","clip","left_ppm","top_ppm","right_ppm","bottom_ppm"],
                "properties":{
                    "edit":{"const":"set_clip_crop"},"clip":super::unsigned_schema(),
                    "left_ppm":edge.clone(),"top_ppm":edge.clone(),
                    "right_ppm":edge.clone(),"bottom_ppm":edge
                },"additionalProperties":false}
        }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows include optional crop describing only that containing clip's saved transform.crop in left/top/right/bottom order. New rows always include it; old absence is unavailable. A constant state has required value as exactly four canonical finite f32 strings, retaining raw -0 or out-of-domain stored fractions. Any authored keys yield custom without sampling or exposing keys; nonfinite constants yield invalid. This raw read is not effective source/camera/render geometry, validity or permission. set_clip_crop is an edit_batch operation with required canonical unsigned decimal-string clip and left_ppm/top_ppm/right_ppm/bottom_ppm. Each edge is0..950000; opposing integer sums are at most990000. Bounds precede ordinary f32(ppm)/1000000 conversion; no floating arguments, clamping or normalization. It resolves one unique CURRENT-focused picture clip, excluding annotations. Authored crop keys, missing/ambiguous IDs, local/ancestor locks and existing Busy/live/pending guards refuse even equality. Only constant crop.value changes; other channels, source/time/sync/IDs, selection and view remain. Admitted equal resulting fractions are true no-ops retaining zero signs/history/async authority. Non-root edits also require the existing unchanged Root-wrapper fixed point. Current references, atomic batch rollback, one Undo, exact retry receipts and changed notifications remain. No source probe, path, reframe, partner expansion, source alpha or new render policy is introduced."
    ));
}
