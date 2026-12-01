//! One strict existing-key easing operation, without changing other schemas.
use serde_json::{Value, json};
pub(super) fn extend(edit: &mut Value) {
    let easing =
        json!({"type":"string", "enum":["linear","ease_in","ease_out","ease_in_out","hold"]});
    edit["properties"]
        .as_object_mut()
        .expect("edit properties")
        .entry("easing")
        .or_insert(easing.clone());
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    let time = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]*)$","maxLength":19});
    edit["allOf"].as_array_mut().expect("edit conditions").push(json!({
        "if":{"properties":{"edit":{"const":"set_clip_opacity_key_easing"}},"required":["edit"]},
        "then":{"required":["edit","clip","time","easing"],"properties":{
            "edit":{"const":"set_clip_opacity_key_easing"},"clip":clip,"time":time,"easing":easing},"additionalProperties":false}}));
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} set_clip_opacity_key_easing requires saved positive clip, exact clip-relative time0..duration inclusive as canonical decimal STRING ticks and required strict lowercase easing linear/ease_in/ease_out/ease_in_out/hold. It changes only the outgoing easing of one EXISTING opacity key; it never creates keys, changes values/times/other channels or resets curves. Missing key refuses. The same safe ordered finite in-cue opacity curve, current focused picture identity, locks/ancestor fixed-point, owner/ref/Busy/live/pending/human-draft, atomic rollback/one Undo/retry guards apply before equality. Same easing is a true pure-key no-op preserving history/async custody, including unrelated legacy NaN. Existing opacity_keys bounded raw readback already returns easing; no new sampling, source, renderer, resource, view or settings policy."
    ));
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::protocol::*;
    #[test]
    fn opacity_key_easing_wire_all_five_strict_values_and_closed_schema_preserve_old_conditions() {
        for tag in ["linear", "ease_in", "ease_out", "ease_in_out", "hold"] {
            let wire = json!({"edit":"set_clip_opacity_key_easing","clip":"18446744073709551615","time":"0","easing":tag});
            let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(edit).unwrap(), wire);
        }
        for bad in [
            json!({"edit":"set_clip_opacity_key_easing","clip":"1","time":"0"}),
            json!({"edit":"set_clip_opacity_key_easing","clip":"1","time":0,"easing":"linear"}),
            json!({"edit":"set_clip_opacity_key_easing","clip":"01","time":"0","easing":"linear"}),
            json!({"edit":"set_clip_opacity_key_easing","clip":"1","time":"0","easing":null}),
            json!({"edit":"set_clip_opacity_key_easing","clip":"1","time":"0","easing":"Linear"}),
            json!({"edit":"set_clip_opacity_key_easing","clip":"1","time":"0","easing":{"linear":null}}),
            json!({"edit":"set_clip_opacity_key_easing","clip":"1","time":"0","easing":"linear","opacity_ppm":"0"}),
        ] {
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        for (clip, time) in [(0, 0), (1, -1)] {
            assert!(
                Request {
                    version: API_VERSION,
                    sequence: U64(1),
                    document: None,
                    command: Command::EditBatch {
                        operations: vec![Edit::SetClipOpacityKeyEasing {
                            clip: U64(clip),
                            time: I64(time),
                            easing: TransitionEasing::Hold
                        }]
                    }
                }
                .validate()
                .is_err()
            );
        }
        let mut schema = json!({"properties":{"easing":{"old":true},"time":{"old":true}},"allOf":[{"old":true}]});
        extend(&mut schema);
        assert_eq!(schema["properties"]["easing"], json!({"old":true}));
        assert_eq!(schema["properties"]["time"], json!({"old":true}));
        assert_eq!(schema["allOf"][0], json!({"old":true}));
        assert_eq!(
            schema["allOf"][1]["then"]["required"],
            json!(["edit", "clip", "time", "easing"])
        );
        assert_eq!(schema["allOf"][1]["then"]["additionalProperties"], false);
        assert!(
            Capabilities::default()
                .batch_edits
                .contains(&"set_clip_opacity_key_easing".to_owned())
        );
    }
}
