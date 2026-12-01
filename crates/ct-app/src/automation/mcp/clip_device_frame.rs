//! Generic drawn-frame kind at edit scope; transition's nested kind is unchanged.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let kind = json!({"type":"string","enum":["laptop","monitor","phone","tablet","browser"]});
    edit["properties"]["kind"] = kind.clone();
    edit["properties"]["light"] = json!({"type":"boolean"});
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({"if":{"properties":{"edit":{"const":"set_clip_device_frame"}},"required":["edit"]},"then":{
        "required":["edit","clip","kind","light"],"properties":{"edit":{"const":"set_clip_device_frame"},"clip":super::unsigned_schema(),"kind":kind,"light":{"type":"boolean"}},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"clear_clip_device_frame"}},"required":["edit"]},"then":{
        "required":["edit","clip"],"properties":{"edit":{"const":"clear_clip_device_frame"},"clip":super::unsigned_schema()},"additionalProperties":false}}));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows add optional device_frame: none or saved with BOTH required kind and light; no invalid/numeric state. Kind is exactly the string laptop/monitor/phone/tablet/browser; light is an actual Boolean. Older missing is unavailable. These are raw saved generic drawn-frame settings, not a real device/browser or source/permission claim. set_clip_device_frame requires clip plus complete kind and light without defaults, coercion or partial update. clear_clip_device_frame takes only clip and removes only that slot. Edit-level kind is independent of transition.kind's nested tagged object; all existing transition family/direction/easing contracts stay unchanged. Existing rendered-style eligibility excludes Annotation/Background even equal/Clear; unique current target/owner/ref/focus/locks/Busy/live/pending/E22/nonroot fixed-point/atomic one Undo/retry/noop/notification rules remain. Other picture/audio/source/time/style values and shared color/radius/old bounds remain. No device access/browser launch, source path/resource/template lookup, renderer/model/settings or file/output authority is added."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_frame_schema_keeps_nested_transition_kinds_and_old_style_unions_exact() {
        let mut schema = json!({"properties":{},"allOf":[]});
        super::super::clip_transitions::extend(&mut schema);
        super::super::clip_chroma_key::extend(&mut schema);
        super::super::clip_picture_frame::extend(&mut schema);
        super::super::clip_shadow_glow::extend(&mut schema);
        let old = schema.clone();
        assert!(old["properties"].get("kind").is_none());
        assert!(old["properties"].get("light").is_none());
        extend(&mut schema);
        for (key, value) in old["properties"].as_object().unwrap() {
            assert_eq!(&schema["properties"][key], value);
        }
        let prior = old["allOf"].as_array().unwrap();
        let conditions = schema["allOf"].as_array().unwrap();
        assert_eq!(&conditions[..prior.len()], prior.as_slice());
        assert_eq!(conditions.len(), prior.len() + 2);
        assert_eq!(
            schema["properties"]["kind"],
            json!({"type":"string","enum":["laptop","monitor","phone","tablet","browser"]})
        );
        assert_eq!(schema["properties"]["light"], json!({"type":"boolean"}));
        let set = &conditions[prior.len()]["then"];
        assert_eq!(set["required"], json!(["edit", "clip", "kind", "light"]));
        assert_eq!(set["additionalProperties"], false);
        assert_eq!(set["properties"].as_object().unwrap().len(), 4);
        assert!(set["properties"]["kind"].get("default").is_none());
        assert!(set["properties"]["light"].get("default").is_none());
        assert_eq!(
            conditions[prior.len() + 1]["then"]["required"],
            json!(["edit", "clip"])
        );
        assert_eq!(
            conditions[prior.len() + 1]["then"]["additionalProperties"],
            false
        );
        assert_eq!(
            schema["properties"]["transition"]["properties"]["kind"]["oneOf"]
                .as_array()
                .unwrap()
                .len(),
            11
        );
    }
}
