//! Explicit region amount units; existing masks/feather/style domains stay exact.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let pixels =
        json!({"type":"string","pattern":"^(?:[1-9][0-9]{3,4}|1[0-9]{5}|200000)$","maxLength":6});
    let ratio = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,5}|1000000)$","maxLength":7});
    let amount = json!({"oneOf":[
        {"type":"object","required":["unit","millipixels"],"properties":{"unit":{"const":"pixels"},"millipixels":pixels},"additionalProperties":false},
        {"type":"object","required":["unit","ppm"],"properties":{"unit":{"const":"ratio"},"ppm":ratio},"additionalProperties":false}
    ]});
    let feather =
        json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,4}|1[0-9]{5}|200000)$","maxLength":6});
    edit["properties"]["amount"] = amount.clone();
    edit["properties"]["ellipse"] = json!({"type":"boolean"});
    edit["allOf"].as_array_mut().expect("existing edit conditions").push(json!({
        "if":{"properties":{"edit":{"const":"set_annotation_region"}},"required":["edit"]},"then":{
            "required":["edit","clip","amount","feather_millipixels","ellipse"],"properties":{"edit":{"const":"set_annotation_region"},"clip":super::unsigned_schema(),"amount":amount,"feather_millipixels":feather,"ellipse":{"type":"boolean"}},"additionalProperties":false}
    }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows add optional annotation_region: none when not a region-effect Annotation, otherwise stored with ALL required kind blur/pixelate/highlight/spotlight,amount,feather,ellipse. Amount/feather are independently nullable canonical finite-f32 STRINGs; explicit null reports that saved nonfinite scalar without hiding kind/other data. Finite -0/out-of-UI values remain raw, older missing is unavailable, with no effective rendering/unit-admission or source inference. set_annotation_region requires clip,amount,feather_millipixels,ellipse. Amount is a CLOSED tagged object {{unit:pixels,millipixels:canonicalU64STRING1000..200000}} or {{unit:ratio,ppm:canonicalU64STRING0..1000000}}; no float/coercion/default/extra fields. Typed current-kind guards narrow Blur<=100000millipixels, Pixelate>=2000millipixels, and permit ratio ONLY for Highlight/Spotlight. Units never change kind or create an effect. Required feather_millipixels canonical unsigned STRING0..200000 uses f32(integer)/1000 pixels; ellipse is an actual Boolean. Pixels amount uses f32(integer)/1000, ratio f32(integer)/1000000, no clamp or normalization. Only existing region amount/feather/ellipse change; kind/shape/text/other styles/source/time remain. Ordinary unique current target/owner/ref/focus/locks/Busy/live/pending/E22/nonroot fixed-point/atomic rollback/one Undo/retry/noop/notification rules remain. Existing global feather and all other schema properties/closed branches remain exact; amount and ellipse had no collision. No paths/resource/file/device/output grants or renderer/model/schema/settings changes."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annotation_region_schema_closes_both_units_without_changing_existing_feather_or_styles() {
        let mut schema = json!({"properties":{},"allOf":[]});
        super::super::clip_chroma_key::extend(&mut schema);
        super::super::clip_picture_frame::extend(&mut schema);
        super::super::clip_mask::extend(&mut schema);
        super::super::clip_freeze_region::extend(&mut schema);
        super::super::annotation_geometry::extend(&mut schema);
        let old = schema.clone();
        assert!(old["properties"].get("amount").is_none());
        extend(&mut schema);
        for (key, value) in old["properties"].as_object().unwrap() {
            assert_eq!(&schema["properties"][key], value);
        }
        let prior = old["allOf"].as_array().unwrap();
        let conditions = schema["allOf"].as_array().unwrap();
        assert_eq!(&conditions[..prior.len()], prior.as_slice());
        assert_eq!(conditions.len(), prior.len() + 1);
        let set = &conditions[prior.len()]["then"];
        assert_eq!(
            set["required"],
            json!(["edit", "clip", "amount", "feather_millipixels", "ellipse"])
        );
        assert_eq!(set["properties"].as_object().unwrap().len(), 5);
        assert_eq!(set["additionalProperties"], false);
        assert_eq!(set["properties"]["amount"], schema["properties"]["amount"]);
        let units = set["properties"]["amount"]["oneOf"].as_array().unwrap();
        assert_eq!(units.len(), 2);
        assert_eq!(units[0]["required"], json!(["unit", "millipixels"]));
        assert_eq!(units[0]["properties"]["unit"]["const"], "pixels");
        assert_eq!(units[0]["additionalProperties"], false);
        assert_eq!(units[1]["required"], json!(["unit", "ppm"]));
        assert_eq!(units[1]["properties"]["unit"]["const"], "ratio");
        assert_eq!(units[1]["additionalProperties"], false);
        assert_eq!(
            set["properties"]["feather_millipixels"],
            old["properties"]["feather_millipixels"]
        );
        assert_eq!(set["properties"]["ellipse"], json!({"type":"boolean"}));
        assert_eq!(
            schema["properties"].as_object().unwrap().len(),
            old["properties"].as_object().unwrap().len() + 2
        );
    }
}
