//! Closed question-object/ID union on the existing atomic edit batch.
use super::protocol;
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let mut id = super::unsigned_schema();
    id["pattern"] = json!("^[1-9][0-9]*$");
    let text = json!({"type":"string","maxLength":protocol::MAX_TRAINING_QUESTION_TEXT_BYTES,"not":{"pattern":r"\u0000"},"description":"Literal text, <=8192UTF8bytes and noNUL. maxLength counts characters; typed Rust byte check is authoritative."});
    // Do not substitute an ECMAScript whitespace class for Rust str::trim.
    let mut required_text = text.clone();
    required_text["minLength"] = json!(1);
    let question = json!({"type":"object","required":["id","time","prompt","choices","correct","correct_feedback","incorrect_feedback"],"properties":{
        "id":id.clone(),"time":{"type":"string","pattern":"^(?:0|[1-9][0-9]{0,18})$","maxLength":19},"prompt":required_text.clone(),"choices":{"type":"array","minItems":2,"maxItems":8,"items":required_text},"correct":{"type":"integer","minimum":0,"maximum":7},"correct_feedback":text.clone(),"incorrect_feedback":text
    },"additionalProperties":false});
    edit["properties"]["question"] = json!({"anyOf":[question.clone(),id.clone()]});
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({"if":{"properties":{"edit":{"const":"upsert_training_question"}},"required":["edit"]},"then":{"required":["edit","question"],"properties":{"edit":{"const":"upsert_training_question"},"question":question},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"remove_training_question"}},"required":["edit"]},"then":{"required":["edit","question"],"properties":{"edit":{"const":"remove_training_question"},"question":id},"additionalProperties":false}}));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} upsert_training_question requires a complete closed question object with ALL id,time,prompt,choices,correct,correct_feedback,incorrect_feedback. ID is a positive canonicalU64 STRING; time a nonnegative canonical signed-i64 ROOT tick STRING, stored even outside current content. Required prompt and2..8choices must each trim to nonempty only for admission; exact original whitespace/Unicode/multiline/markup-looking content is stored without normalization/interpretation. Each text including both required possibly-empty feedback strings is<=8192UTF8bytes and noNUL; the typed byte/Unicode-trim check is authoritative, schema maxLength counts characters. Correct is an actual JSONu8 integer0..choices.len-1, not string/float. Existing entire model1MiB combined text/256question/256hotspot and unique cross-kind identity bounds remain core guards. A unique matching question is replaced IN PLACE; a new explicit unusedID appends, no allocation or sorting. remove_training_question requires question as only a positive canonicalID STRING, removes that question only; missing/cross-kind/ambiguous/retired-in-this-batch identities refuse atomically. ROOT focus only and every root track incl empty must be unlocked, even admitted equality. Normal owner/ref/Busy/live/pending/E22/atomic rollback/one Undo/retry/changed-notification/noop rules remain; root captions/clips/source/hotspots/pass percent unchanged. Existing global clocks/schemas remain; no learner/attempt state, content-time clamp, HTML/export/file/resource/device/output grant or project schema/model/settings change."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn training_question_schema_closes_complete_object_and_id_union_without_widening_old_text() {
        let mut edit = json!({"properties":{"text":{"type":"string","maxLength":protocol::MAX_TEXT_BYTES},"time":super::super::signed_schema()},"allOf":[]});
        super::super::training_pass::extend(&mut edit);
        let old = edit.clone();
        assert!(old["properties"].get("question").is_none());
        extend(&mut edit);
        for (key, value) in old["properties"].as_object().unwrap() {
            assert_eq!(&edit["properties"][key], value);
        }
        let prior = old["allOf"].as_array().unwrap();
        let conditions = edit["allOf"].as_array().unwrap();
        assert_eq!(&conditions[..prior.len()], prior.as_slice());
        assert_eq!(conditions.len(), prior.len() + 2);
        let upsert = &conditions[prior.len()]["then"];
        let remove = &conditions[prior.len() + 1]["then"];
        for rule in [upsert, remove] {
            assert_eq!(rule["required"], json!(["edit", "question"]));
            assert_eq!(rule["properties"].as_object().unwrap().len(), 2);
            assert_eq!(rule["additionalProperties"], false);
        }
        let question = &upsert["properties"]["question"];
        assert_eq!(
            question["required"],
            json!([
                "id",
                "time",
                "prompt",
                "choices",
                "correct",
                "correct_feedback",
                "incorrect_feedback"
            ])
        );
        assert_eq!(question["properties"].as_object().unwrap().len(), 7);
        assert_eq!(question["additionalProperties"], false);
        assert_eq!(question["properties"]["choices"]["minItems"], 2);
        assert_eq!(question["properties"]["choices"]["maxItems"], 8);
        assert_eq!(
            question["properties"]["correct"],
            json!({"type":"integer","minimum":0,"maximum":7})
        );
        assert_eq!(question["properties"]["prompt"]["maxLength"], 8192);
        assert_eq!(question["properties"]["id"]["pattern"], "^[1-9][0-9]*$");
        assert_eq!(
            edit["properties"]["question"],
            json!({"anyOf":[question,remove["properties"]["question"]]})
        );
        assert_eq!(edit["properties"]["text"]["maxLength"], 4096);
    }
}
