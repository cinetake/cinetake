//! Complete transform-exposure slot; no shared style property is widened.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let exposure = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,7}|[1-6][0-9]{8}|70[0-4][0-9]{6}|705[0-5][0-9]{5}|705600000)$","maxLength":9});
    edit["properties"]["exposure"] = exposure.clone();
    edit["properties"]["include_camera"] = json!({"type":"boolean"});
    edit["properties"]["include_content"] = json!({"type":"boolean"});
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({"if":{"properties":{"edit":{"const":"set_clip_motion_blur"}},"required":["edit"]},"then":{
        "required":["edit","clip","exposure","include_camera"],"properties":{"edit":{"const":"set_clip_motion_blur"},"clip":super::unsigned_schema(),"exposure":exposure,"include_camera":{"type":"boolean"},"include_content":{"type":"boolean"}},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"clear_clip_motion_blur"}},"required":["edit"]},"then":{
        "required":["edit","clip"],"properties":{"edit":{"const":"clear_clip_motion_blur"},"clip":super::unsigned_schema()},"additionalProperties":false}}));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows add optional motion_blur: none or saved with BOTH required exposure (canonical signed-i64 tick STRING) and include_camera (actual Boolean). Older missing is unavailable. Saved negative/out-of-policy exposure remains raw metadata, without validity, sampling or source-permission inference. set_clip_motion_blur requires clip plus the complete exposure/include_camera configuration; writes accept 0..705600000 owning-composition ticks (one second), no defaults, clamp, conversion, partial update or source-time interpretation. Explicit saved zero exposure is distinct from clearing. clear_clip_motion_blur takes only clip and removes only that slot. Existing MotionBlur::supports eligibility is video-bound Media, Color or Group, even equal/Clear; it is narrower than generic picture styles. Ordinary unique current target/owner/ref/focus/locks/Busy/live/pending/E22/nonroot fixed-point/atomic one Undo/retry/noop/notification rules remain. Other clip/style/audio/source/time data stay; existing nine-sample, center-content, owning-camera and render/refusal behavior is unchanged. Optional include_content (Boolean, absent = false, and omitted from readback when false) re-renders the clip's complete animated picture at every sample; decoded video stays the center picture. No new camera policy, video motion estimation, source temporal decode, resource/file/device/output authority or settings."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motion_blur_schema_requires_full_slot_and_preserves_prior_style_conditions() {
        let mut schema = json!({"properties":{},"allOf":[]});
        super::super::clip_transitions::extend(&mut schema);
        super::super::clip_crop::extend(&mut schema);
        super::super::clip_chroma_key::extend(&mut schema);
        super::super::clip_picture_frame::extend(&mut schema);
        super::super::clip_shadow_glow::extend(&mut schema);
        super::super::clip_device_frame::extend(&mut schema);
        super::super::clip_mask::extend(&mut schema);
        let old = schema.clone();
        assert!(old["properties"].get("exposure").is_none());
        assert!(old["properties"].get("include_camera").is_none());
        extend(&mut schema);
        for (key, value) in old["properties"].as_object().unwrap() {
            assert_eq!(&schema["properties"][key], value);
        }
        let prior = old["allOf"].as_array().unwrap();
        let conditions = schema["allOf"].as_array().unwrap();
        assert_eq!(&conditions[..prior.len()], prior.as_slice());
        assert_eq!(conditions.len(), prior.len() + 2);
        assert_eq!(
            schema["properties"].as_object().unwrap().len(),
            old["properties"].as_object().unwrap().len() + 3
        );
        let set = &conditions[prior.len()]["then"];
        assert_eq!(
            set["required"],
            json!(["edit", "clip", "exposure", "include_camera"])
        );
        assert_eq!(set["properties"].as_object().unwrap().len(), 5);
        // The content flag is optional (absent = false), never required.
        assert_eq!(
            set["properties"]["include_content"],
            json!({"type":"boolean"})
        );
        assert_eq!(set["additionalProperties"], false);
        assert_eq!(
            set["properties"]["exposure"],
            schema["properties"]["exposure"]
        );
        assert_eq!(set["properties"]["exposure"]["maxLength"], 9);
        assert_eq!(
            set["properties"]["exposure"]["pattern"],
            "^(?:0|[1-9][0-9]{0,7}|[1-6][0-9]{8}|70[0-4][0-9]{6}|705[0-5][0-9]{5}|705600000)$"
        );
        assert_eq!(
            set["properties"]["include_camera"],
            json!({"type":"boolean"})
        );
        assert!(set["properties"]["include_camera"].get("default").is_none());
        let clear = &conditions[prior.len() + 1]["then"];
        assert_eq!(clear["required"], json!(["edit", "clip"]));
        assert_eq!(clear["properties"].as_object().unwrap().len(), 2);
        assert_eq!(clear["additionalProperties"], false);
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
