//! Strict exact-time opacity-key edits on the existing automation command.
use serde_json::{Value, json};
pub(super) fn extend(edit: &mut Value) {
    let ticks = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]*)$","maxLength":19});
    let ppm = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,5}|1000000)$","maxLength":7});
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    edit["properties"]
        .as_object_mut()
        .unwrap()
        .entry("opacity_ppm")
        .or_insert(ppm.clone());
    for tag in ["upsert_clip_opacity_key", "remove_clip_opacity_key"] {
        let mut fields = json!({"edit":{"const":tag},"clip":clip,"time":ticks});
        let mut required = vec!["edit", "clip", "time"];
        if tag == "upsert_clip_opacity_key" {
            fields["opacity_ppm"] = ppm.clone();
            required.push("opacity_ppm");
        }
        edit["allOf"].as_array_mut().unwrap().push(json!({
            "if":{"properties":{"edit":{"const":tag}},"required":["edit"]},
            "then":{"required":required,"properties":fields,"additionalProperties":false}}));
    }
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().unwrap();
    command["description"] = json!(format!(
        "{old} upsert_clip_opacity_key takes required clip,time,opacity_ppm and remove_clip_opacity_key takes clip,time: canonical decimal STRING saved positive ClipId, exact clip-relative ticks0..duration inclusive and unsigned opacity_ppm0..1000000. No FPS snap/clamp, easing input or source/partner edit. Same Properties picture eligibility and unique current-focus identity/local+ancestor locks, owner/ref/Busy/live/pending/human-draft/atomic rollback/one Undo/retry apply. Existing key updates retain easing; new keys use ordinary EaseInOut. Removal keeps remaining curves; final-key removal promotes the last animated value to constant exactly as ordinary UI. Saved mutation curves must be sorted, distinct, finite and within the current cue; no normalization of trimmed/custom clocks. New additions beyond64 refuse, safe larger-curve updates/removals remain possible. Guarded equal upserts and missing-key removals are true no-ops retaining bits/history/async custody even with unrelated legacy NaN. Inspect adds optional opacity_keys{{key_count,keys,keys_truncated}}: new rows present, old missing unavailable. First64 saved keys retain raw relative ticks/easing and required nullable canonical finite-f32 value, nonfinite explicit null; truncation never deletes data. Raw saved keys do not claim curve validity, sampling, renderer/permission or source identity; no file/path/child access."
    ));
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::protocol::*;
    #[test]
    fn opacity_keys_wire_required_raw_null_cap_and_closed_conditions_preserve_old_schema() {
        let valid = json!({"edit":"upsert_clip_opacity_key","clip":"18446744073709551615","time":"0","opacity_ppm":"1000000"});
        let parsed: Edit = serde_json::from_value(valid.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), valid);
        for bad in [
            json!({"edit":"upsert_clip_opacity_key","clip":"1","time":0,"opacity_ppm":"1"}),
            json!({"edit":"upsert_clip_opacity_key","clip":"1","time":"01","opacity_ppm":"1"}),
            json!({"edit":"upsert_clip_opacity_key","clip":"1","time":"0"}),
            json!({"edit":"remove_clip_opacity_key","clip":"1","time":"0","opacity_ppm":"1"}),
        ] {
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        let key = json!({"time":"-9223372036854775808","value":null,"easing":"hold"});
        let raw: ClipOpacityKey = serde_json::from_value(key.clone()).unwrap();
        assert_eq!(serde_json::to_value(raw).unwrap(), key);
        let mut missing = key.clone();
        missing.as_object_mut().unwrap().remove("value");
        assert!(serde_json::from_value::<ClipOpacityKey>(missing).is_err());
        let old = json!({"id":"1","track":"2","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"1"});
        let row: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert!(row.opacity_keys.is_none());
        assert_eq!(serde_json::to_value(row).unwrap(), old);
        let mut channel = ct_model::Animatable::constant(1.0_f32);
        for index in 0..65 {
            channel.set_at(ct_model::Time(index), 1.0, true);
        }
        channel.keyframes[0].value = f32::NAN;
        let raw = ClipOpacityKeys::from_saved(&channel);
        assert_eq!(raw.key_count, U64(65));
        assert_eq!(raw.keys.len(), 64);
        assert!(raw.keys_truncated);
        assert!(raw.keys[0].value.is_none());
        let mut schema = json!({"properties":{"time":{"old":true},"opacity_ppm":{"old":true}},"allOf":[{"old":true}]});
        extend(&mut schema);
        assert_eq!(schema["properties"]["time"], json!({"old":true}));
        assert_eq!(schema["properties"]["opacity_ppm"], json!({"old":true}));
        assert_eq!(schema["allOf"][0], json!({"old":true}));
        assert_eq!(
            schema["allOf"][1]["then"]["required"],
            json!(["edit", "clip", "time", "opacity_ppm"])
        );
        assert_eq!(schema["allOf"][2]["then"]["additionalProperties"], false);
        for operation in [
            Edit::UpsertClipOpacityKey {
                clip: U64(1),
                time: I64(-1),
                opacity_ppm: U64(0),
            },
            Edit::UpsertClipOpacityKey {
                clip: U64(1),
                time: I64(0),
                opacity_ppm: U64(1000001),
            },
        ] {
            assert!(
                Request {
                    version: API_VERSION,
                    sequence: U64(1),
                    document: None,
                    command: Command::EditBatch {
                        operations: vec![operation]
                    }
                }
                .validate()
                .is_err()
            );
        }
    }
}
