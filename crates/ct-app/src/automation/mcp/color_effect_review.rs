//! Open only the existing human custom-color review from a retained parsed grant.
use serde_json::{Value, json};

pub(super) fn extend(tool: &mut Value) {
    let document = tool["inputSchema"]["properties"]["document"]["anyOf"][1].clone();
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let mut id = super::unsigned_schema();
    id["not"] = json!({"const":"0"});
    command.as_object_mut().expect("command schema").entry("allOf").or_insert_with(||json!([])).as_array_mut().expect("command conditions").push(json!({
        "if":{"properties":{"command":{"const":"review_color_effect_from_grant"}},"required":["command"]},
        "then":{"required":["command","clip","grant"],"additionalProperties":false,"properties":{"command":{"const":"review_color_effect_from_grant"},"clip":id,"grant":id}}
    }));
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} review_color_effect_from_grant requires ONLY positive canonical U64 STRING clip/grant and the latest nonnull current DocumentRef. Optional Grants.color_effect exposes only a current ready .ctfx grant ID; older omission is unavailable, consult capabilities. A local user must Choose one bounded .ctfx package, wait for owned parsing/Join, review metadata, then explicitly Approve. Handler performs NO file/metadata/read/parse/native/GPU work and accepts no wire paths, expressions or parameters. It opens the existing human custom-color review with the retained parsed package defaults on the EXACT already-selected unique CURRENT-focus ordinary moving Media clip with video. No implicit selection/seek/focus or source grant. Strong owner/ref/focus/epoch/revision/stamp, local/ancestor locks, Root-wrapper fixed point, Busy/live/pending/jobs/keyboard/open format and existing human draft guards apply before opening/consumption. Successful ColorEffectReviewOpened returns document,clip ONLY and does not claim a model edit or changed flag. The one-shot grant is consumed only after review opens; unexpected consume failure revokes ONLY that newly owned review. Exact retries reuse the receipt after review close/Undo without reopening; a new sequence cannot reuse consumed authority. Session holds a strong opaque review-origin handle until revoke; disconnect/Disable/observed editor replacement clears only that exact owned open draft and never an unrelated human draft. No numeric-owner fallback. Existing genuine paused-player-frame/GPU Preview and explicit local Apply remain required; no command auto-previews/applies, weakens Apply, changes history/model/source/settings, or grants effect execution approval. Input ownership retains approved resources under existing budgets/retirement; this command adds no engine/parser/schema/dependency or file authority."
    ));
    tool["inputSchema"].as_object_mut().expect("input schema").entry("allOf").or_insert_with(||json!([])).as_array_mut().expect("input conditions").push(json!({
        "if":{"properties":{"command":{"properties":{"command":{"const":"review_color_effect_from_grant"}},"required":["command"]}},"required":["command"]},
        "then":{"required":["document"],"properties":{"document":document}}
    }));
}

#[cfg(test)]
#[path = "color_effect_review/tests.rs"]
mod tests;
