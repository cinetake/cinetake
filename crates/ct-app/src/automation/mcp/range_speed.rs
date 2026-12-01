//! Closed root range-tempo operation; no caller FPS, track subset or UI range.
use serde_json::{Value, json};
fn factor() -> Value {
    json!({"type":"string","pattern":"^(?:[1-9][0-9]{5,6}|10000000)$","maxLength":8})
}
pub(super) fn extend(edit: &mut Value) {
    let properties = edit["properties"].as_object_mut().expect("edit properties");
    properties
        .entry("start")
        .or_insert_with(super::signed_schema);
    properties.entry("end").or_insert_with(super::signed_schema);
    properties.entry("factor_ppm").or_insert_with(factor);
    let tick = json!({"type":"string","pattern":"^(0|[1-9][0-9]*)$","maxLength":19});
    edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions")
        .push(json!({
            "if":{"properties":{"edit":{"const":"speed_range"}},"required":["edit"]},
            "then":{"required":["edit","start","end","factor_ppm"],"properties":{
                "edit":{"const":"speed_range"},"start":tick,"end":tick,"factor_ppm":factor()
            },"additionalProperties":false}
        }));
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} speed_range is a root-only edit_batch operation with required canonical signed-i64 tick STRING start/end (0<=start<end<=current root content) and unsigned decimal STRING factor_ppm100000..10000000. It uses ordinary Timeline speed-of-range with the current project frame rate and all tracks, no caller FPS/track/path/UI-range argument. The initial bounded profile refuses Group/Lottie, nonempty locked tracks and moving Media boundary crossings: Split explicitly first when needed. Every original clip ID and each moving Media source binding/in/out interval must remain exact; frame/PPM quantization can conservatively refuse without deleting hidden material. Success returns normal snapped start/end, not a promise of an exact requested effective factor. Guarded factor1000000 is a true unchanged original-range/no-history request and does not resnap. Normal captions/markers/keys/sync, one Undo, rollback, exact retry and existing owner/reference/Busy/live/pending/human-draft guards remain. No seek/selection/settings or host range change, source acquisition, alignment/clock-drift algorithm, output or device permission is added."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::protocol::{
        API_VERSION, Capabilities, Command, Edit, I64, Request, U64,
    };
    #[test]
    fn speed_range_wire_and_schema_are_closed_and_keep_old_conditions() {
        let value =
            json!({"edit":"speed_range","start":"0","end":"1411200000","factor_ppm":"2000000"});
        let edit: Edit = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(&edit).unwrap(), value);
        for bad in [
            json!({"edit":"speed_range","start":"0","end":"2"}),
            json!({"edit":"speed_range","start":0,"end":"2","factor_ppm":"2000000"}),
            json!({"edit":"speed_range","start":"0","end":"2","factor_ppm":2.0}),
            json!({"edit":"speed_range","start":"00","end":"2","factor_ppm":"2000000"}),
            json!({"edit":"speed_range","start":"0","end":"2","factor_ppm":"2000000","fps":"30"}),
        ] {
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        for (start, end, factor) in [
            (-1, 2, 2_000_000),
            (1, 1, 2_000_000),
            (0, 1, 99_999),
            (0, 1, 10_000_001),
        ] {
            assert!(
                Request {
                    version: API_VERSION,
                    sequence: U64(1),
                    document: None,
                    command: Command::EditBatch {
                        operations: vec![Edit::SpeedRange {
                            start: I64(start),
                            end: I64(end),
                            factor_ppm: U64(factor)
                        }]
                    }
                }
                .validate()
                .is_err()
            );
        }
        let mut schema = json!({"properties":{"start":{"retained":true}},"allOf":[{"old":true}]});
        extend(&mut schema);
        assert_eq!(schema["properties"]["start"], json!({"retained":true}));
        assert_eq!(schema["allOf"][0], json!({"old":true}));
        let rule = &schema["allOf"][1]["then"];
        assert_eq!(
            rule["required"],
            json!(["edit", "start", "end", "factor_ppm"])
        );
        assert_eq!(rule["additionalProperties"], false);
        assert_eq!(rule["properties"]["factor_ppm"], factor());
        assert!(
            Capabilities::default()
                .batch_edits
                .contains(&"speed_range".to_owned())
        );
    }
}
