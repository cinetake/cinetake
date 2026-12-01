//! Normal range-copy semantics through one closed same-document edit.
use serde_json::{Value, json};
pub(super) fn extend(edit: &mut Value) {
    let ticks = json!({"type":"string","pattern":"^(0|[1-9][0-9]*)$","maxLength":19});
    let mut track = super::unsigned_schema();
    track["pattern"] = json!("^[1-9][0-9]*$");
    edit["allOf"].as_array_mut().expect("existing edit conditions").push(json!({
        "if":{"properties":{"edit":{"const":"copy_range_at"}},"required":["edit"]},
        "then":{"required":["edit","start","end","time","track"],"properties":{
            "edit":{"const":"copy_range_at"},"start":ticks.clone(),"end":ticks.clone(),"time":ticks,"track":track
        },"additionalProperties":false}
    }));
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} copy_range_at requires ONLY start,end,time as canonical signed-i64 tick STRINGs and a positive canonical saved target base-track ID STRING. Require 0<=start<end<=ROOT content end and destination time>=0. It privately calls normal Timeline::copy_range/paste within the same document, copying CLIPS only, not manual caption lane or timeline markers. The relative source row base is the LOWEST GLOBALLY NONEMPTY ROOT ROW, even if that row has no intersection; never reinterpret it as the lowest intersecting row. Initial ROOT profile uses existing bounded metadata/key/clock admission<=64 root clips, no Group/Lottie/nonempty locked track, and the same qualified Media including STILL, Color/static Annotation Shape/Line without Sketch as duplicate_clips_at. ANY positive clip intersection shorter than the model1ms minimum refuses, never silently drops. Checked cut/source/key rebases and translated ends precede normal copying. Every occupied relative copied row requires an EXISTING unlocked nonmagnetic exact free destination, no fallback/new tracks. Normal boundary cuts remove affected transitions/audio fades and rebase keys; copying/remapping remains the model's authority, not a custom retimer. Candidate checks preserve originals/track metadata/manual captions/lane markers/camera, fresh IDs and exact cropped source/time/row/duration. created follows normal copied order. Common root/owner/ref/Busy/live/locks/atomic rollback/one Undo/exact retry remain. No host/editor clipboard, implicit seek/selection/UI range/settings/source-file/resource or output authority is added."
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
    fn copy_range_wire_and_closed_schema_require_all_exact_clocks_without_old_property_changes() {
        let wire = json!({"edit":"copy_range_at","start":"0","end":"1","time":"9223372036854775807","track":"18446744073709551615"});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
        assert!(request(edit).validate().is_ok());
        for field in ["start", "end", "time", "track"] {
            let mut bad = wire.clone();
            bad.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        for (field, value) in [
            ("start", json!(0)),
            ("end", json!(1.0)),
            ("time", json!("-0")),
            ("track", json!("01")),
            ("path", json!("unused")),
            ("clips", json!([])),
        ] {
            let mut bad = wire.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        for (start, end, time) in [(-1, 1, 0), (0, 0, 0), (2, 1, 0), (0, 1, -1)] {
            assert_eq!(
                request(Edit::CopyRangeAt {
                    start: I64(start),
                    end: I64(end),
                    time: I64(time),
                    track: U64(1)
                })
                .validate()
                .unwrap_err()
                .code,
                Code::InvalidEdit
            );
        }
        assert_eq!(
            request(Edit::CopyRangeAt {
                start: I64(0),
                end: I64(1),
                time: I64(0),
                track: U64(0)
            })
            .validate()
            .unwrap_err()
            .code,
            Code::InvalidRequest
        );
        let result = EditResult::CopyRangeAt {
            created: vec![U64(7), U64(2)],
        };
        assert_eq!(
            serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
            result
        );
        let mut edit = json!({"properties":{"start":super::super::signed_schema(),"end":super::super::signed_schema(),"time":super::super::signed_schema(),"track":super::super::unsigned_schema()},"allOf":[{"retained":true}]});
        let before = edit.clone();
        extend(&mut edit);
        assert_eq!(edit["properties"], before["properties"]);
        assert_eq!(edit["allOf"][0], before["allOf"][0]);
        let rule = &edit["allOf"][1]["then"];
        assert_eq!(
            rule["required"],
            json!(["edit", "start", "end", "time", "track"])
        );
        assert_eq!(rule["additionalProperties"], false);
        assert_eq!(rule["properties"].as_object().unwrap().len(), 5);
        let actual = super::super::tool();
        let schema =
            &actual["inputSchema"]["properties"]["command"]["properties"]["operations"]["items"];
        assert!(
            schema["properties"]["edit"]["enum"]
                .as_array()
                .unwrap()
                .contains(&json!("copy_range_at"))
        );
        assert!(
            schema["allOf"]
                .as_array()
                .unwrap()
                .iter()
                .any(|rule| rule["if"]["properties"]["edit"]["const"] == "copy_range_at")
        );
    }
}
