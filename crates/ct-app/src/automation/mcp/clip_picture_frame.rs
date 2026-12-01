//! Existing corners/border; shared color union, exact per-operation RGB/RGBA rules.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let rgba = super::rgba_schema();
    let rgb = json!({"type":"array","minItems":3,"maxItems":3,"items":{"type":"integer","minimum":0,"maximum":255}});
    // Root calls this AFTER ChromaKey: the global field admits either shape,
    // while ChromaKey's local RGB3 and Border's local RGBA4 stay strict.
    edit["properties"]["color"] = json!({"anyOf":[rgb,rgba.clone()]});
    let radius = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,4}|[1-3][0-9]{5}|400000)$","maxLength":6});
    let width = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,4}|100000)$","maxLength":6});
    edit["properties"]["radius_millipixels"] = radius.clone();
    edit["properties"]["width_millipixels"] = width.clone();
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({"if":{"properties":{"edit":{"const":"set_clip_corners"}},"required":["edit"]},"then":{
        "required":["edit","clip","radius_millipixels"],"properties":{"edit":{"const":"set_clip_corners"},"clip":super::unsigned_schema(),"radius_millipixels":radius},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"clear_clip_corners"}},"required":["edit"]},"then":{
        "required":["edit","clip"],"properties":{"edit":{"const":"clear_clip_corners"},"clip":super::unsigned_schema()},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"set_clip_border"}},"required":["edit"]},"then":{
        "required":["edit","clip","color","width_millipixels"],"properties":{"edit":{"const":"set_clip_border"},"clip":super::unsigned_schema(),"color":rgba,"width_millipixels":width},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"clear_clip_border"}},"required":["edit"]},"then":{
        "required":["edit","clip"],"properties":{"edit":{"const":"clear_clip_border"},"clip":super::unsigned_schema()},"additionalProperties":false}}));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows add optional picture_frame with BOTH required independent corners and border saved states. Corners is none, finite with raw radius canonical finite f32 string, or invalid; Border is none, finite with RGBA4 integerbytes and raw width finite f32 string, or invalid. Older missing is unavailable. Signed zero, finite out-of-UI values and transparent present borders remain raw observations without render/source/permission inference. set_clip_corners requires clip plus canonical unsigned STRING radius_millipixels0..400000; set_clip_border requires clip, color exactly4 integerbytes0..255 INCLUDING alpha, and width_millipixels0..100000. Stored sizes use ordinary f32(integer)/1000 canvas pixels at clip scale1, without defaults or clamp. Clear variants require only clip and remove only the named slot. Present zero sizes/alpha0 remain distinct from None. Shared global color permits RGB3 or RGBA4, but each CLOSED local operation remains strict: ChromaKeyRGB3, BorderRGBA4. Existing rendered visual-effects source eligibility excludes Annotation/Background even equal/Clear; raw inspection stays independent. Current unique-target/owner/ref/focus/locks/Busy/live/pending/E22/nonroot fixed-point/atomic one Undo/retry/changed notifications remain with true admitted no-ops. Other visual/audio/source/time, custom shader/LUT/chroma values and all old bounds remain; no renderer/resource/file/device/output or source authority is introduced."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picture_frame_schema_keeps_chroma_rgb_and_border_rgba_strict_under_shared_color_union() {
        let rgb = json!({"type":"array","minItems":3,"maxItems":3,"items":{"type":"integer","minimum":0,"maximum":255}});
        let chroma = json!({"if":{"properties":{"edit":{"const":"set_clip_chroma_key"}},"required":["edit"]},"then":{"required":["edit","clip","color"],"properties":{"edit":{"const":"set_clip_chroma_key"},"clip":super::super::unsigned_schema(),"color":rgb.clone()},"additionalProperties":false}});
        // ChromaKey is not in this base. Root adds the real-module integration
        // assertion after joining its separately frozen source.
        let mut schema = json!({"properties":{"color":rgb.clone(),"foreground":super::super::rgba_schema()},"allOf":[chroma.clone()]});
        super::super::clip_color_adjust::extend(&mut schema);
        super::super::clip_color_param::extend(&mut schema);
        super::super::clip_color_lifecycle::extend(&mut schema);
        super::super::clip_compressor::extend(&mut schema);
        let old = schema.clone();
        extend(&mut schema);
        for (key, value) in old["properties"].as_object().unwrap() {
            if key != "color" {
                assert_eq!(&schema["properties"][key], value);
            }
        }
        assert_eq!(
            schema["properties"]["color"],
            json!({"anyOf":[rgb,super::super::rgba_schema()]})
        );
        let prior = old["allOf"].as_array().unwrap();
        let conditions = schema["allOf"].as_array().unwrap();
        assert_eq!(&conditions[..prior.len()], prior.as_slice());
        assert_eq!(conditions[0], chroma);
        assert_eq!(conditions.len(), prior.len() + 4);
        let corners = &conditions[prior.len()]["then"];
        assert_eq!(
            corners["required"],
            json!(["edit", "clip", "radius_millipixels"])
        );
        assert_eq!(corners["additionalProperties"], false);
        assert_eq!(
            corners["properties"]["radius_millipixels"]["pattern"],
            "^(?:0|[1-9][0-9]{0,4}|[1-3][0-9]{5}|400000)$"
        );
        let border = &conditions[prior.len() + 2]["then"];
        assert_eq!(
            border["required"],
            json!(["edit", "clip", "color", "width_millipixels"])
        );
        assert_eq!(border["additionalProperties"], false);
        assert_eq!(border["properties"]["color"], super::super::rgba_schema());
        assert_eq!(border["properties"]["color"]["minItems"], 4);
        assert_eq!(
            border["properties"]["width_millipixels"]["pattern"],
            "^(?:0|[1-9][0-9]{0,4}|100000)$"
        );
        for at in [prior.len() + 1, prior.len() + 3] {
            assert_eq!(conditions[at]["then"]["required"], json!(["edit", "clip"]));
            assert_eq!(conditions[at]["then"]["additionalProperties"], false);
        }
    }

    #[test]
    fn actual_combined_chroma_and_border_schema_keeps_independent_rgb_lengths() {
        let mut schema = serde_json::json!({"properties":{},"allOf":[]});
        super::super::clip_chroma_key::extend(&mut schema);
        let chroma = schema["allOf"].as_array().unwrap().clone();
        super::extend(&mut schema);
        let all = schema["allOf"].as_array().unwrap();
        assert_eq!(&all[..chroma.len()], chroma.as_slice());
        let global = &schema["properties"]["color"]["anyOf"];
        assert_eq!(global[0]["minItems"], 3);
        assert_eq!(global[0]["maxItems"], 3);
        assert_eq!(global[1]["minItems"], 4);
        assert_eq!(global[1]["maxItems"], 4);
        let local = |name: &str| {
            all.iter()
                .find(|r| r["if"]["properties"]["edit"]["const"] == name)
                .unwrap()["then"]["properties"]["color"]
                .clone()
        };
        assert_eq!(local("set_clip_chroma_key")["minItems"], 3);
        assert_eq!(local("set_clip_chroma_key")["maxItems"], 3);
        assert_eq!(local("set_clip_border")["minItems"], 4);
        assert_eq!(local("set_clip_border")["maxItems"], 4);
    }
}
