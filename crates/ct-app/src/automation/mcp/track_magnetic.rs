//! Existing packing flag, explicit desired state on the same atomic batch tool.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    edit["properties"]
        .as_object_mut()
        .expect("edit properties")
        .entry("magnetic")
        .or_insert_with(|| json!({"type":"boolean"}));
    let mut track = super::unsigned_schema();
    track["pattern"] = json!("^[1-9][0-9]*$");
    edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions")
        .push(json!({
            "if":{"properties":{"edit":{"const":"set_track_magnetic"}},"required":["edit"]},
            "then":{"required":["edit","track","magnetic"],"properties":{
                "edit":{"const":"set_track_magnetic"},"track":track,"magnetic":{"type":"boolean"}
            },"additionalProperties":false}
        }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} set_track_magnetic requires a positive canonical saved track ID STRING and the explicit desired magnetic BOOLEAN. It exposes existing track packing, not a user setting or new timing policy. Initial writes require ROOT focus and one unique unlocked track; original owner/ref/Busy/live/pending/locks apply even on equality. The target clips and complete saved-sync/edit-link closure are limited to 64; locked/ambiguous partners refuse, never silently unlink. Checked clock/packing/follower admission runs before the ordinary model operation on a private copy, and collateral metadata changes refuse atomically. True admitted equality performs no normalization/history/notification; changed state uses normal Timeline::set_magnetic packing, transition fitting, caption and recording following with one batch Undo. It can move related clips and captions; it does not mean only the flag changes. No source/stream/text/file/selection/playhead/range/settings authority is added. Existing owned-preview teardown retains normal ownership restoration. inspect_tracks includes optional magnetic copied from stored metadata, even busy/locked: missing older field is unavailable, whereas explicit false is a known stored false; read is not edit admission."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::protocol::*;

    #[test]
    fn magnetic_wire_and_schema_require_explicit_bool_and_keep_old_track_fields() {
        for desired in [false, true] {
            let wire = json!({"edit":"set_track_magnetic","track":"18446744073709551615","magnetic":desired});
            let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
            assert!(
                Request {
                    version: API_VERSION,
                    sequence: U64(1),
                    document: None,
                    command: Command::EditBatch {
                        operations: vec![edit]
                    }
                }
                .validate()
                .is_ok()
            );
        }
        for wire in [
            json!({"edit":"set_track_magnetic","track":"1"}),
            json!({"edit":"set_track_magnetic","magnetic":false}),
            json!({"edit":"set_track_magnetic","track":1,"magnetic":false}),
            json!({"edit":"set_track_magnetic","track":"01","magnetic":false}),
            json!({"edit":"set_track_magnetic","track":"1","magnetic":null}),
            json!({"edit":"set_track_magnetic","track":"1","magnetic":"true"}),
            json!({"edit":"set_track_magnetic","track":"1","magnetic":1}),
            json!({"edit":"set_track_magnetic","track":"1","magnetic":true,"pack":true}),
        ] {
            assert!(serde_json::from_value::<Edit>(wire).is_err());
        }
        let zero = Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![Edit::SetTrackMagnetic {
                    track: U64(0),
                    magnetic: false,
                }],
            },
        };
        assert_eq!(zero.validate().unwrap_err().code, Code::InvalidRequest);
        let legacy = json!({"id":"1","track_index":"0","name":null,"name_truncated":false,"locked":false,"hidden":false,"muted":false,"clip_count":"0"});
        let old: TrackInfo = serde_json::from_value(legacy.clone()).unwrap();
        assert_eq!(old.magnetic, None);
        assert_eq!(serde_json::to_value(old).unwrap(), legacy);
        for desired in [false, true] {
            let mut wire = legacy.clone();
            wire["magnetic"] = json!(desired);
            let row: TrackInfo = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(row.magnetic, Some(desired));
            assert_eq!(serde_json::to_value(row).unwrap(), wire);
        }
        let result = EditResult::SetTrackMagnetic { track: U64(1) };
        assert_eq!(
            serde_json::to_value(&result).unwrap(),
            json!({"edit":"set_track_magnetic","track":"1"})
        );
        let mut edit = json!({"properties":{"track":super::super::unsigned_schema(),"muted":{"type":"boolean"}},"allOf":[{"retained":true}]});
        let before = edit.clone();
        extend(&mut edit);
        for (name, value) in before["properties"].as_object().unwrap() {
            assert_eq!(&edit["properties"][name], value);
        }
        assert_eq!(edit["allOf"][0], before["allOf"][0]);
        let rule = &edit["allOf"][1]["then"];
        assert_eq!(rule["required"], json!(["edit", "track", "magnetic"]));
        assert_eq!(rule["properties"].as_object().unwrap().len(), 3);
        assert_eq!(rule["properties"]["magnetic"]["type"], "boolean");
        assert_eq!(rule["additionalProperties"], false);
        let connected = super::super::tool();
        let actual =
            &connected["inputSchema"]["properties"]["command"]["properties"]["operations"]["items"];
        assert!(
            actual["properties"]["edit"]["enum"]
                .as_array()
                .unwrap()
                .contains(&json!("set_track_magnetic"))
        );
        assert!(
            actual["allOf"]
                .as_array()
                .unwrap()
                .iter()
                .any(|rule| rule["if"]["properties"]["edit"]["const"] == "set_track_magnetic")
        );
    }
}
