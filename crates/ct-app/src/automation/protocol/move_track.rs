//! Saved IDs and the existing bottom-up Above/Below tags; no index/path alias.
use super::*;
use serde_json::json;

#[test]
fn move_track_wire_uses_saved_ids_exact_above_below_and_refuses_self() {
    for (side, literal) in [(TrackSide::Above, "above"), (TrackSide::Below, "below")] {
        let wire =
            json!({"edit":"move_track","track":"18446744073709551615","anchor":"1","side":literal});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(
            edit,
            Edit::MoveTrack {
                track: U64(u64::MAX),
                anchor: U64(1),
                side,
            }
        );
        assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
        let request = Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![edit],
            },
        };
        let original = request.clone();
        assert!(request.validate().is_ok());
        assert_eq!(request, original);
    }
    for malformed in [
        json!({"edit":"move_track","anchor":"1","side":"above"}),
        json!({"edit":"move_track","track":"2","side":"below"}),
        json!({"edit":"move_track","track":"2","anchor":"1"}),
        json!({"edit":"move_track","track":2,"anchor":"1","side":"above"}),
        json!({"edit":"move_track","track":"2","anchor":"01","side":"above"}),
        json!({"edit":"move_track","track":"2","anchor":"1","side":"before"}),
        json!({"edit":"move_track","track":"2","anchor":"1","side":"after"}),
        json!({"edit":"move_track","track":"2","anchor":"1","side":{"above":null}}),
        json!({"edit":"move_track","track":"2","anchor":"1","side":"above","index":0}),
        json!({"edit":"move_track","track":"2","anchor":"1","side":"below","path":[]}),
    ] {
        assert!(serde_json::from_value::<Edit>(malformed).is_err());
    }
    let request = Request {
        version: API_VERSION,
        sequence: U64(1),
        document: None,
        command: Command::EditBatch {
            operations: vec![Edit::MoveTrack {
                track: U64(2),
                anchor: U64(2),
                side: TrackSide::Above,
            }],
        },
    };
    let original = request.clone();
    assert_eq!(request.validate().unwrap_err().code, Code::InvalidEdit);
    assert_eq!(request, original);
    let result = EditResult::MoveTrack { track: U64(2) };
    let wire = json!({"edit":"move_track","track":"2"});
    assert_eq!(serde_json::to_value(&result).unwrap(), wire);
    assert_eq!(serde_json::from_value::<EditResult>(wire).unwrap(), result);
    assert!(
        Capabilities::default()
            .batch_edits
            .iter()
            .any(|edit| edit == "move_track")
    );
}
