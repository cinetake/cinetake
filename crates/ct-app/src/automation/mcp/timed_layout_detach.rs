//! Existing pair recipe recovery, without layout synthesis or source authority.
use serde_json::{Value, json};
pub(super) fn extend(edit: &mut Value) {
    let mut id = super::unsigned_schema();
    id["not"] = json!({"const":"0"});
    edit["allOf"].as_array_mut().expect("edit conditions").push(json!({
        "if":{"properties":{"edit":{"const":"detach_timed_layout"}},"required":["edit"]},
        "then":{"required":["edit","screen","camera"],"properties":{
            "edit":{"const":"detach_timed_layout"},"screen":id,"camera":id},"additionalProperties":false}
    }));
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} detach_timed_layout inside edit_batch takes explicit screen/camera as distinct positive canonical decimal-string saved clip IDs in the CURRENT focus, not an implicit selection or global/child search. It reuses the existing timed_layout::detach recovery operation: only take both saved timed_layout Option slots, keeping every current baked/manual key, shape, geometry, effects, source/audio/clock, partners, links, captions and view. Detach does not requalify source, saved-role, layer order, overlap, duration or recipe and never regenerates; existing recovery deliberately permits stale/missing-source/None recipes. Normal merged-root structural validation remains authoritative for a changed publication. It grants no layout synthesis, pairing/sync closure, unlink, file/probe/decode or settings authority. Missing/ambiguous IDs and local/ancestor locks refuse, including equal None slots. Standard strong owner/current ref/Busy/live/pending/keyboard/open-human-format-draft guards and safe unchanged root-wrapper merge admission precede equality. Pure detach batches compare recipe presence plus stored track/clip identity after every guard, not unrelated recipe/Project float PartialEq, so legacy NaN cannot create spurious history or revoke async custody. The result is detach_timed_layout with screen/camera only. Mixed batches remain atomic, with one Undo/Redo, exact retry/stale guards and ordinary change notifications."
    ));
}
#[cfg(test)]
#[path = "timed_layout_detach/tests.rs"]
mod tests;
