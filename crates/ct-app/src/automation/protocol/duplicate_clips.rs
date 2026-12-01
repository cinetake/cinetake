//! Bounded requested IDs only; target/partner eligibility belongs to the Actor.
use super::{MAX_EDIT_CLIPS, U64};

pub(super) fn valid(clips: &[U64]) -> bool {
    (1..=MAX_EDIT_CLIPS).contains(&clips.len())
        && !clips
            .iter()
            .enumerate()
            .any(|(index, id)| clips[..index].contains(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::protocol::{
        API_VERSION, Capabilities, Code, Command, Edit, EditResult, Request,
    };
    use serde_json::json;

    fn request(clips: Vec<U64>) -> Request {
        Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![Edit::DuplicateClips { clips }],
            },
        }
    }

    #[test]
    fn duplicate_clips_wire_bounds_unique_ids_and_exact_request_order_are_explicit() {
        let wire = json!({"edit":"duplicate_clips","clips":["18446744073709551615","0"]});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(
            edit,
            Edit::DuplicateClips {
                clips: vec![U64(u64::MAX), U64(0)]
            }
        );
        assert_eq!(serde_json::to_value(edit).unwrap(), wire);
        for clips in [vec![U64(0)], (0..64).map(U64).collect()] {
            let request = request(clips);
            let original = request.clone();
            assert!(request.validate().is_ok());
            assert_eq!(request, original, "admission never sorts or rewrites IDs");
        }
        for clips in [vec![], vec![U64(7), U64(7)], (0..65).map(U64).collect()] {
            let request = request(clips);
            let original = request.clone();
            assert_eq!(request.validate().unwrap_err().code, Code::InvalidRequest);
            assert_eq!(request, original);
        }
        for malformed in [
            json!({"edit":"duplicate_clips"}),
            json!({"edit":"duplicate_clips","clips":null}),
            json!({"edit":"duplicate_clips","clips":"1"}),
            json!({"edit":"duplicate_clips","clips":[1]}),
            json!({"edit":"duplicate_clips","clips":["01"]}),
            json!({"edit":"duplicate_clips","clips":["-1"]}),
            json!({"edit":"duplicate_clips","clips":["18446744073709551616"]}),
            json!({"edit":"duplicate_clips","clips":["1"],"at":"0"}),
            json!({"edit":"duplicate_clips","clips":["1"],"path":"unapproved"}),
        ] {
            assert!(serde_json::from_value::<Edit>(malformed).is_err());
        }
        assert!(
            serde_json::from_str::<Edit>(
                r#"{"edit":"duplicate_clips","clips":["1"],"clips":["2"]}"#
            )
            .is_err()
        );
        let result = EditResult::DuplicateClips {
            created: vec![U64(9), U64(2), U64(u64::MAX)],
        };
        let result_wire =
            json!({"edit":"duplicate_clips","created":["9","2","18446744073709551615"]});
        assert_eq!(serde_json::to_value(&result).unwrap(), result_wire);
        assert_eq!(
            serde_json::from_value::<EditResult>(result_wire).unwrap(),
            result
        );
        assert!(
            Capabilities::default()
                .batch_edits
                .iter()
                .any(|edit| edit == "duplicate_clips")
        );
    }
}
