//! Explicit bounded requested IDs only; whole-model grouping belongs to the core.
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
    fn group_wire_requires_explicit_unique_saved_ids_without_name_or_focus_arguments() {
        let group = json!({"edit":"group_clips","clips":["18446744073709551615","0"]});
        let edit: Edit = serde_json::from_value(group.clone()).unwrap();
        assert_eq!(serde_json::to_value(&edit).unwrap(), group);
        assert!(request(edit).validate().is_ok());
        let full = request(Edit::GroupClips {
            clips: (0..64).map(U64).collect(),
        });
        let original = full.clone();
        assert!(full.validate().is_ok());
        assert_eq!(full, original);
        for clips in [vec![], vec![U64(7), U64(7)], (0..65).map(U64).collect()] {
            assert_eq!(
                request(Edit::GroupClips { clips })
                    .validate()
                    .unwrap_err()
                    .code,
                Code::InvalidRequest
            );
        }
        let ungroup = json!({"edit":"ungroup_clip","clip":"18446744073709551615"});
        let edit: Edit = serde_json::from_value(ungroup.clone()).unwrap();
        assert_eq!(serde_json::to_value(&edit).unwrap(), ungroup);
        assert!(request(edit).validate().is_ok());
        for invalid in [
            json!({"edit":"group_clips"}),
            json!({"edit":"group_clips","clips":[1]}),
            json!({"edit":"group_clips","clips":["01"]}),
            json!({"edit":"group_clips","clips":["1"],"name":"custom"}),
            json!({"edit":"group_clips","clips":["1"],"focus":true}),
            json!({"edit":"ungroup_clip"}),
            json!({"edit":"ungroup_clip","clip":1}),
            json!({"edit":"ungroup_clip","clip":"1","path":[]}),
        ] {
            assert!(serde_json::from_value::<Edit>(invalid).is_err());
        }
        for (result, wire) in [
            (
                EditResult::GroupClips { group: U64(9) },
                json!({"edit":"group_clips","group":"9"}),
            ),
            (
                EditResult::UngroupClip {
                    created: vec![U64(7), U64(2)],
                },
                json!({"edit":"ungroup_clip","created":["7","2"]}),
            ),
        ] {
            assert_eq!(serde_json::to_value(&result).unwrap(), wire);
            assert_eq!(serde_json::from_value::<EditResult>(wire).unwrap(), result);
        }
        for tag in ["group_clips", "ungroup_clip"] {
            assert!(
                Capabilities::default()
                    .batch_edits
                    .iter()
                    .any(|edit| edit == tag)
            );
        }
    }
}
