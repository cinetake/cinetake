//! Existing visualizer routing and discrete spectrum geometry only.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let source = json!({"oneOf":[
        {"type":"object","required":["state"],"properties":{"state":{"const":"composition"}},"additionalProperties":false},
        {"type":"object","required":["state"],"properties":{"state":{"const":"unbound"}},"additionalProperties":false},
        {"type":"object","required":["state","track"],"properties":{"state":{"const":"track"},"track":super::unsigned_schema()},"additionalProperties":false}
    ]});
    edit["properties"]["source"] = source.clone();
    edit["properties"]["bands"] = json!({"type":"integer","enum":[8,16,32]});
    let rules = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    rules.push(json!({"if":{"properties":{"edit":{"const":"set_annotation_audio_source"}},"required":["edit"]},"then":{
        "required":["edit","clip","source"],"properties":{"edit":{"const":"set_annotation_audio_source"},"clip":super::unsigned_schema(),"source":source},"additionalProperties":false}}));
    rules.push(json!({"if":{"properties":{"edit":{"const":"set_annotation_spectrum_bands"}},"required":["edit"]},"then":{
        "required":["edit","clip","bands"],"properties":{"edit":{"const":"set_annotation_spectrum_bands"},"clip":super::unsigned_schema(),"bands":{"type":"integer","enum":[8,16,32]}},"additionalProperties":false}}));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} set_annotation_audio_source requires clip and a CLOSED source object: state composition, state unbound, or state track with a canonical unsigned decimal STRING track ID. Only an existing audio visualizer qualifies. The referenced track must be unique in the current focused timeline; it may be the visualizer's own track and its muted/hidden/locked flags do not forbid reading. Only the edited clip's track must be unlocked. set_annotation_spectrum_bands requires clip and integer bands8,16or32, only an existing AudioSpectrum annotation. Neither creates a visualizer or changes colors, size, timing, audio samples or other fields. New clip inspection includes optional annotation_audio: none for nonvisualizer, otherwise stored with required source and actual stored bands for all visualizer kinds. Track readback is raw local identity, not row ordinal, device/source lookup or validated availability. Older missing is unavailable. Composition uses the existing owning mix; track uses the existing local pre-master route; unbound stays unavailable, never silent fallback. Existing owner/ref/focus/locks/Busy/live/pending/E22/fixed-point/atomic rollback/one Undo/retry/noop rules remain. No new source acquisition, audio device, renderer, schema or resource authority."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visualizer_schema_closes_local_source_and_discrete_bands_without_altering_old_members() {
        let mut schema =
            json!({"properties":{"duration":super::super::duration_schema()},"allOf":[]});
        super::super::annotation_sketch::extend(&mut schema);
        let old = schema.clone();
        extend(&mut schema);
        for (name, value) in old["properties"].as_object().unwrap() {
            assert_eq!(&schema["properties"][name], value);
        }
        let prior = old["allOf"].as_array().unwrap();
        let current = schema["allOf"].as_array().unwrap();
        assert_eq!(&current[..prior.len()], prior.as_slice());
        assert_eq!(current.len(), prior.len() + 2);
        let source = &current[prior.len()]["then"];
        assert_eq!(source["required"], json!(["edit", "clip", "source"]));
        assert_eq!(source["additionalProperties"], false);
        for variant in source["properties"]["source"]["oneOf"].as_array().unwrap() {
            assert_eq!(variant["additionalProperties"], false);
        }
        let bands = &current[prior.len() + 1]["then"];
        assert_eq!(bands["properties"]["bands"]["enum"], json!([8, 16, 32]));
        assert_eq!(bands["additionalProperties"], false);
    }
}
