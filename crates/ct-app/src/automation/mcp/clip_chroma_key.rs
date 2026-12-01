//! Complete existing ChromaKey; RGB is separate from existing RGBA properties.
use serde_json::{Value, json};

fn rgb_schema() -> Value {
    json!({"type":"array","minItems":3,"maxItems":3,"items":{"type":"integer","minimum":0,"maximum":255}})
}

pub(super) fn extend(edit: &mut Value) {
    let color = rgb_schema();
    let ppm = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,5}|1000000)$","maxLength":7,
        "description":"Required canonical unsigned PPM0..1000000; saved through ordinary f32(integer)/1000000. No numeric JSON, defaults or clamp."});
    edit["properties"]["color"] = color.clone();
    for name in ["tolerance_ppm", "softness_ppm", "despill_ppm"] {
        edit["properties"][name] = ppm.clone();
    }
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({"if":{"properties":{"edit":{"const":"set_clip_chroma_key"}},"required":["edit"]},"then":{
        "required":["edit","clip","color","tolerance_ppm","softness_ppm","despill_ppm"],
        "properties":{"edit":{"const":"set_clip_chroma_key"},"clip":super::unsigned_schema(),"color":color,"tolerance_ppm":ppm.clone(),"softness_ppm":ppm.clone(),"despill_ppm":ppm},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"clear_clip_chroma_key"}},"required":["edit"]},"then":{
        "required":["edit","clip"],"properties":{"edit":{"const":"clear_clip_chroma_key"},"clip":super::unsigned_schema()},"additionalProperties":false}}));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows add optional chroma_key: none, finite with required color RGB3 integerbytes and tolerance/softness/despill canonical finite f32 strings, or invalid if any scalar is nonfinite. Older missing is unavailable. Finite legacy/out-of-UI-range values and -0 remain raw observations, not a source/render/keying-validity or permission claim. set_clip_chroma_key requires clip, color (exactly3 integerbytes0..255, no alpha) and tolerance_ppm/softness_ppm/despill_ppm as canonical unsigned decimal STRINGS0..1000000; the wire field is color, never key_color. All values are explicit; the three scalars store ordinary f32(integer)/1000000 without defaults/partial update/clamping. clear_clip_chroma_key takes only clip and removes only that slot. Source eligibility is the existing rendered visual-effects path: has_video sources except Annotation and Background, which do not render these effects; even equal/clear requests retain that guard. Raw inspection stays source-independent. Common unique-target/owner/ref/focus/local+ancestor locks/Busy/live/pending/E22/nonroot fixed-point/atomic one Undo/retry/changed notification rules remain, with true admitted no-ops. ColorAdjust/custom-shader/LUT/mask/style/audio/source/time values and their old bounds remain unchanged. No picker/sample, shader/model/package/GPU job, decoder/file/device/output or resource authority is introduced."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chroma_key_schema_requires_rgb_three_and_preserves_color_custom_and_audio_rules() {
        let mut schema =
            json!({"properties":{"foreground":super::super::rgba_schema()},"allOf":[]});
        super::super::clip_color_adjust::extend(&mut schema);
        super::super::clip_color_param::extend(&mut schema);
        super::super::clip_color_lifecycle::extend(&mut schema);
        super::super::track_ducking::extend(&mut schema);
        super::super::clip_limiter::extend(&mut schema);
        super::super::clip_compressor::extend(&mut schema);
        let old = schema.clone();
        extend(&mut schema);
        for (key, value) in old["properties"].as_object().unwrap() {
            assert_eq!(&schema["properties"][key], value);
        }
        let prior = old["allOf"].as_array().unwrap();
        let conditions = schema["allOf"].as_array().unwrap();
        assert_eq!(&conditions[..prior.len()], prior.as_slice());
        assert_eq!(conditions.len(), prior.len() + 2);
        let set = &conditions[prior.len()]["then"];
        assert_eq!(
            set["required"],
            json!([
                "edit",
                "clip",
                "color",
                "tolerance_ppm",
                "softness_ppm",
                "despill_ppm"
            ])
        );
        assert_eq!(set["additionalProperties"], false);
        assert_eq!(set["properties"].as_object().unwrap().len(), 6);
        assert_eq!(
            set["properties"]["color"],
            json!({"type":"array","minItems":3,"maxItems":3,"items":{"type":"integer","minimum":0,"maximum":255}})
        );
        assert!(set["properties"].get("key_color").is_none());
        for field in ["tolerance_ppm", "softness_ppm", "despill_ppm"] {
            assert_eq!(set["properties"][field]["type"], "string");
            assert_eq!(
                set["properties"][field]["pattern"],
                "^(?:0|[1-9][0-9]{0,5}|1000000)$"
            );
            assert!(set["properties"][field].get("default").is_none());
        }
        let clear = &conditions[prior.len() + 1]["then"];
        assert_eq!(clear["required"], json!(["edit", "clip"]));
        assert_eq!(clear["additionalProperties"], false);
        assert_eq!(clear["properties"].as_object().unwrap().len(), 2);
    }
}
