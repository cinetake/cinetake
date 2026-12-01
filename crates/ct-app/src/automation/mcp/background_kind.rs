//! A closed existing-background edit; keep the established global kind union.
use serde_json::{Value, json};
pub(super) fn extend(edit: &mut Value) {
    edit["allOf"].as_array_mut().expect("existing edit conditions").push(json!({
        "if":{"properties":{"edit":{"const":"set_background_kind"}},"required":["edit"]},
        "then":{"required":["edit","clip","kind"],"properties":{
            "edit":{"const":"set_background_kind"},"clip":{"type":"string","pattern":"^[1-9][0-9]*$"},
            "kind":{"type":"string","enum":["gradient","radial","flow","waves","stripes","bokeh"]}},
            "additionalProperties":false}}));
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} set_background_kind requires ONLY positive saved clip and lowercase kind gradient/radial/flow/waves/stripes/bokeh using the existing BackgroundCreateKind input. It targets one unique existing Background in the current focus and changes ONLY its saved kind, like the properties ComboBox; colors, speed, scale, angle, source clocks, keys and all other content remain. No gallery preset, Background::new/default replacement, implicit creation or normalization. Existing optional background_palette Saved.kind observes the result with literal Pascal-case model spelling; older omission is unavailable. Existing global kind union and DeviceFrame/AddBackground closed branches stay unchanged. Normal owner/ref/Busy/live/pending/ancestor and original-track locks, nonroot fixed-point guard, atomic rollback/one Undo/retry/noop remain, even for equal kind. Admitted pure equal-kind batches remain history/async-inert despite unrelated legacy NaN. No renderer, model, schema, settings, resources, paths, shader, file or acquisition authority is added."
    ));
}
