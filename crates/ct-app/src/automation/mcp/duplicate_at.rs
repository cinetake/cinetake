//! Explicit existing-track paste, preserving all old automatic-duplicate rules.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let mut id = super::unsigned_schema();
    id["pattern"] = json!("^[1-9][0-9]*$");
    edit["allOf"].as_array_mut().expect("existing edit conditions").push(json!({
        "if":{"properties":{"edit":{"const":"duplicate_clips_at"}},"required":["edit"]},
        "then":{"required":["edit","clips","time","track"],"properties":{
            "edit":{"const":"duplicate_clips_at"},"clips":{"type":"array","minItems":1,"maxItems":64,"uniqueItems":true,"items":id.clone()},"track":id,
            "time":{"type":"string","pattern":"^(0|[1-9][0-9]*)$","maxLength":19}
        },"additionalProperties":false}
    }));
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} duplicate_clips_at requires ONLY clips (1..64 unique positive canonical saved ID STRINGs), time (nonnegative canonical signed-i64 ROOT tick STRING), and track (positive saved destination base-track ID STRING). It exposes same-document private copy_clips/paste with complete saved-sync/edit-link source closure<=64, never host/system/editor clipboard. Initial ROOT profile uses bounded checked inventory<=64 existing clips, no Group/Lottie/nonempty locked track; sources are saved-bound ordinary Media INCLUDING existing stills, Color and static annotation Shape/Line without Sketch. Every occupied copied relative row must have an EXISTING unlocked NONMAGNETIC destination row and exact free requested interval. Missing space/rows or collision refuses: no automatic next-track fallback, new tracks or repacking. Checked translated starts/ends/source capacity precede ordinary copy/paste; candidate verifies original clips/track metadata/manual captions/camera/markers unchanged after copies are removed, fresh unique created IDs and exact track/time/duration/source clocks. Normal model pasted link/sync/sidechain remapping remains authoritative; same-document uncopied local sources use the existing private-copy authority. Result created IDs follow normal timeline/copy order, NOT request order. Each changed batch is one Undo; stale/locks/Busy/live/owner/ref/atomic rollback/retry remain. No automatic selection, seek/range/settings/source-file/resource/output/device authority. Generic duplicate_clips and its old still refusal remain unchanged."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::protocol::*;
    fn request(edit: Edit) -> Request {
        Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![edit],
            },
        }
    }
    #[test]
    fn duplicate_at_wire_and_closed_schema_require_explicit_destination_without_old_changes() {
        let wire = json!({"edit":"duplicate_clips_at","clips":["18446744073709551615","1"],"time":"0","track":"7"});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
        assert!(request(edit).validate().is_ok());
        for field in ["clips", "time", "track"] {
            let mut value = wire.clone();
            value.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Edit>(value).is_err());
        }
        for (field, value) in [
            ("clips", json!([1])),
            ("clips", json!(["01"])),
            ("time", json!(0)),
            ("time", json!("-0")),
            ("track", json!(7)),
            ("track", json!("01")),
            ("path", json!("unused")),
        ] {
            let mut bad = wire.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        for clips in [
            vec![],
            vec![U64(0)],
            vec![U64(1), U64(1)],
            (1..=65).map(U64).collect(),
        ] {
            assert_eq!(
                request(Edit::DuplicateClipsAt {
                    clips,
                    time: I64(0),
                    track: U64(1)
                })
                .validate()
                .unwrap_err()
                .code,
                Code::InvalidRequest
            );
        }
        assert_eq!(
            request(Edit::DuplicateClipsAt {
                clips: vec![U64(1)],
                time: I64(0),
                track: U64(0)
            })
            .validate()
            .unwrap_err()
            .code,
            Code::InvalidRequest
        );
        assert_eq!(
            request(Edit::DuplicateClipsAt {
                clips: vec![U64(1)],
                time: I64(-1),
                track: U64(1)
            })
            .validate()
            .unwrap_err()
            .code,
            Code::InvalidEdit
        );
        let result = EditResult::DuplicateClipsAt {
            created: vec![U64(8), U64(2)],
        };
        assert_eq!(
            serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
            result
        );
        let mut schema = json!({"properties":{"time":super::super::signed_schema(),"track":super::super::unsigned_schema(),"clips":{"retained":true}},"allOf":[{"retained":true}]});
        let before = schema.clone();
        extend(&mut schema);
        assert_eq!(schema["properties"], before["properties"]);
        assert_eq!(schema["allOf"][0], before["allOf"][0]);
        let rule = &schema["allOf"][1]["then"];
        assert_eq!(rule["required"], json!(["edit", "clips", "time", "track"]));
        assert_eq!(rule["additionalProperties"], false);
        assert_eq!(rule["properties"].as_object().unwrap().len(), 4);
        assert_eq!(rule["properties"]["clips"]["maxItems"], 64);
        assert_eq!(rule["properties"]["clips"]["uniqueItems"], true);
        let tool = super::super::tool();
        let actual =
            &tool["inputSchema"]["properties"]["command"]["properties"]["operations"]["items"];
        assert!(
            actual["properties"]["edit"]["enum"]
                .as_array()
                .unwrap()
                .contains(&json!("duplicate_clips_at"))
        );
        assert!(
            actual["allOf"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["if"]["properties"]["edit"]["const"] == "duplicate_clips_at")
        );
    }
}
