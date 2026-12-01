//! Closed root hotspot integer geometry; no URL or source/path input.
use super::protocol;
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let mut id = super::unsigned_schema();
    id["pattern"] = json!("^[1-9][0-9]*$");
    let ticks = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,18})$","maxLength":19});
    let ppm = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,5}|1000000)$","maxLength":7});
    let hotspot = json!({"type":"object","required":["id","label","start","end","target","rect_ppm"],"properties":{
        "id":id.clone(),"label":{"type":"string","minLength":1,"maxLength":protocol::MAX_TRAINING_HOTSPOT_TEXT_BYTES,"not":{"pattern":r"\u0000"},"description":"Literal nonempty-after-Rust-trim label, <=8192UTF8bytes and noNUL; no normalization. Schema character limit is only a hint; typed byte/trim check authoritative."},"start":ticks.clone(),"end":ticks.clone(),"target":ticks,"rect_ppm":{"type":"array","minItems":4,"maxItems":4,"items":ppm,"description":"Required canonical integer PPM x,y,width,height. x/y<1000000,width/height>0,checked opposing sums<=1000000; typed service enforces complete tuple before ordinary normalized model conversion. No floats/clamp."}
    },"additionalProperties":false});
    edit["properties"]["hotspot"] = json!({"anyOf":[hotspot.clone(),id.clone()]});
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({"if":{"properties":{"edit":{"const":"upsert_training_hotspot"}},"required":["edit"]},"then":{"required":["edit","hotspot"],"properties":{"edit":{"const":"upsert_training_hotspot"},"hotspot":hotspot},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"remove_training_hotspot"}},"required":["edit"]},"then":{"required":["edit","hotspot"],"properties":{"edit":{"const":"remove_training_hotspot"},"hotspot":id},"additionalProperties":false}}));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} upsert_training_hotspot requires a complete closed hotspot object with ALL id,label,start,end,target,rect_ppm. Positive canonicalU64 ID STRING, nonnegative canonical signed-i64 ROOT tick STRINGs with start<end and target>=0; out-of-content times remain storage-valid, never clamped/export-admitted. Label literal<=8192UTF8bytes,noNUL,nonempty after Rust trim for admission only; exact original text stays, no URL interpretation/normalization. rect_ppm is EXACTLY4canonical unsigned decimal STRINGs x,y,width,height, each0..1000000; x/y strictly<1000000,width/height strictly>0,checked x+width/y+height<=1000000 BEFORE ordinary normalized f64 model conversion. No float input/clamp. Upsert replaces one existing unique matching hotspot IN PLACE or appends a new explicit unusedID, no sorting/allocator/selection changes. remove_training_hotspot requires hotspot as only a positive canonicalID STRING; missing/cross-kind/ambiguous/retired-in-this-batch identity refuses atomically. ROOT focus/every root track incl empty unlocked and normal owner/ref/Busy/live/pending/E22/atomic rollback/one Undo/retry/noop/changed-notification rules remain. Existing wholeTraining1MiBcombined text/256question/256hotspot/sharedcross-kind identities and model geometry validation remain core guards. Existing questions/pass percent/timeline/source remain unchanged. No arbitrary URL/paths/source/probe/learner attempts, HTML/export/file/device/output authority or model/schema/settings changes."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn training_hotspot_schema_closes_integer_rectangle_and_id_union_without_old_clock_changes() {
        let mut edit = json!({"properties":{"time":super::super::signed_schema(),"text":{"type":"string","maxLength":protocol::MAX_TEXT_BYTES}},"allOf":[]});
        super::super::training_pass::extend(&mut edit);
        let old = edit.clone();
        assert!(old["properties"].get("hotspot").is_none());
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
            assert_eq!(rule["required"], json!(["edit", "hotspot"]));
            assert_eq!(rule["properties"].as_object().unwrap().len(), 2);
            assert_eq!(rule["additionalProperties"], false);
        }
        let hotspot = &upsert["properties"]["hotspot"];
        assert_eq!(
            hotspot["required"],
            json!(["id", "label", "start", "end", "target", "rect_ppm"])
        );
        assert_eq!(hotspot["properties"].as_object().unwrap().len(), 6);
        assert_eq!(hotspot["additionalProperties"], false);
        assert_eq!(hotspot["properties"]["label"]["maxLength"], 8192);
        let rect = &hotspot["properties"]["rect_ppm"];
        assert_eq!(rect["minItems"], 4);
        assert_eq!(rect["maxItems"], 4);
        assert_eq!(rect["items"]["type"], "string");
        assert_eq!(rect["items"]["pattern"], "^(?:0|[1-9][0-9]{0,5}|1000000)$");
        assert_eq!(
            edit["properties"]["hotspot"],
            json!({"anyOf":[hotspot,remove["properties"]["hotspot"]]})
        );
        assert_eq!(edit["properties"]["text"]["maxLength"], 4096);
    }
}
