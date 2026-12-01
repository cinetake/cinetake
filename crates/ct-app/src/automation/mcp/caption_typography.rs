//! Saved caption size/margin, with only the existing two scalar style edits.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let size = json!({"type":"string","pattern":"^(?:[89][0-9]{3}|[1-9][0-9]{4}|[12][0-9]{5}|300000)$","maxLength":6});
    let margin = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,5}|1000000)$","maxLength":7});
    edit["properties"]["size_millipixels"] = size.clone();
    edit["properties"]["margin_millipixels"] = margin.clone();
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({
        "if":{"properties":{"edit":{"const":"set_caption_size"}},"required":["edit"]},
        "then":{"required":["edit","caption","size_millipixels"],"properties":{
            "edit":{"const":"set_caption_size"},"caption":super::unsigned_schema(),"size_millipixels":size
        },"additionalProperties":false}
    }));
    conditions.push(json!({
        "if":{"properties":{"edit":{"const":"set_caption_margin"}},"required":["edit"]},
        "then":{"required":["edit","caption","margin_millipixels"],"properties":{
            "edit":{"const":"set_caption_margin"},"caption":super::unsigned_schema(),"margin_millipixels":margin
        },"additionalProperties":false}
    }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} InspectCaptions rows include optional typography with BOTH required nullable size and margin keys. New replies always include the summary; older missing is unavailable, never guessed defaults. Each finite stored f32 is an exact canonical string, including raw out-of-UI-range values and margin-0; explicit null means the corresponding stored number is nonfinite. This O(1) saved observation does not normalize, validate model data or infer setter permission, effective pixels or font availability. No font name/lookup, file/source access, rendering/sampling or new curve traversal is added. Existing caption paging, current-reference and caption-read Busy/lock arbitration remain. set_caption_size and set_caption_margin are edit_batch operations requiring the saved caption ID and canonical unsigned decimal-string size_millipixels8000..300000 or margin_millipixels0..1000000. Bounds precede the ordinary f32(integer)/1000 conversion: decimal representation rounds to f32, not exact rational millipixel precision. Only the chosen stored size or margin changes; no other style/font/text/timing/IDs/import fields/fade/Typewriter edit. Equal admitted values retain saved bits/history/async authority; ordinary owner/ref/locks/live/pending/E22 correction-Busy/atomic rollback/one Undo/retry rules remain. The shared typed Rust DTO is the admission authority; no second dispatcher, HTML/renderer/schema/locale/font-supply or source permission is introduced."
    ));
}
