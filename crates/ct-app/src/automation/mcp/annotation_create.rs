//! Closed annotation creation input; no top-level kind or timing schema changes.
use super::protocol;
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let annotation = json!({"oneOf":[
        {"type":"object","required":["kind","text"],"properties":{"kind":{"const":"text"},"text":{"type":"string","maxLength":protocol::MAX_TEXT_BYTES}},"additionalProperties":false},
        {"type":"object","required":["kind","shape"],"properties":{"kind":{"const":"shape"},"shape":{"type":"string","enum":["rectangle","rounded_rectangle","ellipse","triangle","speech_bubble"]}},"additionalProperties":false},
        {"type":"object","required":["kind"],"properties":{"kind":{"const":"line"}},"additionalProperties":false},
        {"type":"object","required":["kind","effect"],"properties":{"kind":{"const":"region"},"effect":{"type":"string","enum":["blur","pixelate","highlight","spotlight"]}},"additionalProperties":false}
    ]});
    let ticks = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,18})$","maxLength":19,"description":"Canonical nonnegative signed-i64 ROOT timeline ticks. Typed service checks i64/end representability and duration>=1ms; no clamp or implicit duration."});
    edit["properties"]["annotation"] = annotation.clone();
    edit["allOf"].as_array_mut().expect("existing edit conditions").push(json!({
        "if":{"properties":{"edit":{"const":"add_annotation"}},"required":["edit"]},"then":{
            "required":["edit","track","start","duration","annotation"],"properties":{"edit":{"const":"add_annotation"},"track":super::unsigned_schema(),"start":ticks.clone(),"duration":ticks,"annotation":annotation},"additionalProperties":false}
    }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} add_annotation requires saved track plus exact canonical signed-i64 ROOT start/duration tick STRINGs and a CLOSED annotation object. start>=0,duration>=1ms and representable end are checked before model insertion, without arbitrary upper-duration cap/clamp/default. annotation is kind:text with required literal text STRING<=4096UTF8bytes/noNUL (empty/multiline/Unicode/markup-looking text remains literal); kind:shape with required exact shape string rectangle/rounded_rectangle/ellipse/triangle/speech_bubble; kind:line with no other fields; or kind:region with required effect string blur/pixelate/highlight/spotlight. No arbitrary styles/fonts/configuration, input paths or existing clip/source cloning. Only ROOT focus and one existing unique unlocked nonmagnetic destination track/free span qualify; no automatic track, overlap/ripple/repacking or implicit child/root navigation. Existing model/UI constructors use the current theme at insertion; result add_annotation returns the exact new clip ID. Normal owner/ref/Busy/live/pending/E22/locks/atomic rollback/one Undo/retry/changed-notification rules remain. Existing global start/duration/top-level kind and all old schema branches stay exact. No resource/file/device/output authority, new project schema/model/dependency/locale/settings or acquisition is introduced."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annotation_creation_schema_is_closed_and_does_not_touch_global_kind_or_ticks() {
        let mut schema = json!({"properties":{"start":super::super::signed_schema(),"duration":super::super::duration_schema()},"allOf":[]});
        super::super::clip_device_frame::extend(&mut schema);
        super::super::annotation_geometry::extend(&mut schema);
        let old = schema.clone();
        extend(&mut schema);
        for (key, value) in old["properties"].as_object().unwrap() {
            assert_eq!(&schema["properties"][key], value);
        }
        let prior = old["allOf"].as_array().unwrap();
        let conditions = schema["allOf"].as_array().unwrap();
        assert_eq!(&conditions[..prior.len()], prior.as_slice());
        assert_eq!(conditions.len(), prior.len() + 1);
        let add = &conditions[prior.len()]["then"];
        assert_eq!(
            add["required"],
            json!(["edit", "track", "start", "duration", "annotation"])
        );
        assert_eq!(add["properties"].as_object().unwrap().len(), 5);
        assert_eq!(add["additionalProperties"], false);
        assert_eq!(
            add["properties"]["annotation"],
            schema["properties"]["annotation"]
        );
        let kinds = add["properties"]["annotation"]["oneOf"].as_array().unwrap();
        assert_eq!(kinds.len(), 4);
        for kind in kinds {
            assert_eq!(kind["additionalProperties"], false);
        }
        assert_eq!(kinds[0]["required"], json!(["kind", "text"]));
        assert_eq!(
            kinds[0]["properties"]["text"]["maxLength"],
            protocol::MAX_TEXT_BYTES
        );
        assert_eq!(kinds[2]["required"], json!(["kind"]));
        assert_eq!(add["properties"]["start"], add["properties"]["duration"]);
        assert_eq!(
            schema["properties"].as_object().unwrap().len(),
            old["properties"].as_object().unwrap().len() + 1
        );
    }
}
