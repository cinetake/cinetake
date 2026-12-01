//! One literal update of an existing shape annotation's existing TextBlock.
use super::protocol;
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    // Reuse the existing global text domain; only the new operation is closed.
    edit["allOf"].as_array_mut().expect("existing edit conditions").push(json!({
        "if":{"properties":{"edit":{"const":"update_annotation_text"}},"required":["edit"]},
        "then":{"required":["edit","clip","text"],"properties":{
            "edit":{"const":"update_annotation_text"},"clip":super::unsigned_schema(),
            "text":{"type":"string","maxLength":protocol::MAX_TEXT_BYTES,
                "description":"Required literal annotation text, empty allowed. At most4096 UTF-8 bytes; NUL refused. maxLength is a character hint; typed service byte validation is authoritative. No trimming, markup interpretation or normalization."}
        },"additionalProperties":false}
    }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows add optional annotation_text: none if the clip is not an Annotation with an existing text block, otherwise stored with BOTH required text STRING and text_truncated Boolean. Older missing is unavailable. Stored text is bounded UTF8-safely to1024bytes with explicit truncation, no draft/source/font/path lookup or markup interpretation. update_annotation_text requires canonical clip and literal text STRING (empty allowed, max4096UTF8bytes, NUL refused by the same existing Caption text check). Multiline, Unicode and markup-looking content remain exact text without trim/casefold/normalization. It requires an existing unique unlocked current-focus Shape annotation with an already present TextBlock; only that block's text string changes. It cannot create annotation/text blocks, change kind/shape/style/font/size/source/timing or request files. Exact equality is an admitted true no-op retaining history/async authority. Ordinary owner/ref/focus/locks/Busy/live/pending/E22/nonroot fixed-point/atomic rollback/one Undo/retry/changed-notification rules apply. No font availability, HTML execution, renderer/model/schema/settings, file/device/output or resource authority follows."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annotation_text_schema_closes_only_new_variant_without_changing_shared_text_or_styles() {
        let mut schema = json!({"properties":{"text":{"type":"string","maxLength":protocol::MAX_TEXT_BYTES,"description":"retained caption help"}},"allOf":[]});
        super::super::clip_crop::extend(&mut schema);
        super::super::clip_mask::extend(&mut schema);
        super::super::clip_motion_blur::extend(&mut schema);
        let old = schema.clone();
        extend(&mut schema);
        assert_eq!(schema["properties"], old["properties"]);
        let prior = old["allOf"].as_array().unwrap();
        let conditions = schema["allOf"].as_array().unwrap();
        assert_eq!(&conditions[..prior.len()], prior.as_slice());
        assert_eq!(conditions.len(), prior.len() + 1);
        let update = &conditions[prior.len()]["then"];
        assert_eq!(update["required"], json!(["edit", "clip", "text"]));
        assert_eq!(update["properties"].as_object().unwrap().len(), 3);
        assert_eq!(update["additionalProperties"], false);
        assert_eq!(update["properties"]["text"]["type"], "string");
        assert_eq!(
            update["properties"]["text"]["maxLength"],
            protocol::MAX_TEXT_BYTES
        );
        assert!(update["properties"]["text"].get("default").is_none());
        let mut tool =
            json!({"inputSchema":{"properties":{"command":{"description":"retained help"}}}});
        describe(&mut tool);
        assert!(
            tool["inputSchema"]["properties"]["command"]["description"]
                .as_str()
                .unwrap()
                .starts_with("retained help ")
        );
    }
}
