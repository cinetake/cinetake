//! One closed caption-selection command; edit.caption and raw selection stay exact.
use serde_json::{Value, json};

pub(super) fn extend(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let mut id = super::unsigned_schema();
    id["pattern"] = json!("^[1-9][0-9]*$");
    let caption = json!({"anyOf":[{"type":"null"},id]});
    command["properties"]
        .as_object_mut()
        .expect("command properties")
        .entry("caption")
        .or_insert_with(|| caption.clone());
    command.as_object_mut().expect("command schema").entry("allOf").or_insert_with(||json!([])).as_array_mut().expect("command conditions").push(json!({
        "if":{"properties":{"command":{"const":"select_caption"}},"required":["command"]},"then":{
            "required":["command","caption"],"properties":{"command":{"const":"select_caption"},"caption":caption},"additionalProperties":false}
    }));
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} select_caption requires an EXPLICIT caption member: null clears caption selection, otherwise a positive canonicalU64 saved CaptionId STRING in the CURRENT focused accepted caption lane. Missing is malformed, zero refuses, no row/global/source/draft/child lookup or cue creation. Uses ordinary caption-selection behavior/hooks and current owner/ref/focus/Busy/live/pending/job/keyboard/scope admission, including equality or clear; no cue edit/source permission follows. Success returns caption_selected with ALL required document,caption,changed, caption explicitnull orcanonicalID. No invented model revision/view token, model/history edit, automatic seek, play/settings/source/file/output authority. Ordinary owned-preview teardown retains its existing ownership/restoration semantics. Exact retries retain original receipts without reselecting after later UI movement, new sequences observe current state. Existing SelectionInfo/rawzero-vs-null read semantics, edit_batch.caption and all old command schemas remain exact."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caption_selection_schema_closes_nullable_command_without_changing_edit_caption() {
        let mut tool = json!({"inputSchema":{"properties":{"command":{"description":"retained help","properties":{"operations":{"items":{"properties":{"caption":super::super::unsigned_schema()}}},"time":super::super::signed_schema()},"allOf":[{"retained":true}]}}}});
        let old = tool.clone();
        extend(&mut tool);
        let command = &tool["inputSchema"]["properties"]["command"];
        let prior = &old["inputSchema"]["properties"]["command"];
        for (key, value) in prior["properties"].as_object().unwrap() {
            assert_eq!(&command["properties"][key], value);
        }
        let conditions = command["allOf"].as_array().unwrap();
        assert_eq!(conditions.len(), 2);
        assert_eq!(conditions[0], prior["allOf"][0]);
        let select = &conditions[1]["then"];
        assert_eq!(select["required"], json!(["command", "caption"]));
        assert_eq!(select["properties"].as_object().unwrap().len(), 2);
        assert_eq!(select["additionalProperties"], false);
        assert_eq!(
            select["properties"]["caption"],
            command["properties"]["caption"]
        );
        let alternatives = select["properties"]["caption"]["anyOf"].as_array().unwrap();
        assert_eq!(alternatives.len(), 2);
        assert_eq!(alternatives[0], json!({"type":"null"}));
        assert_eq!(alternatives[1]["type"], "string");
        assert_eq!(alternatives[1]["pattern"], "^[1-9][0-9]*$");
        assert_eq!(
            command["properties"].as_object().unwrap().len(),
            prior["properties"].as_object().unwrap().len() + 1
        );
        assert!(
            command["description"]
                .as_str()
                .unwrap()
                .starts_with("retained help ")
        );
    }
}
