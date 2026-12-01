//! Explicit requested edit links, separate from raw saved recording sync identity.
use super::{ClipSyncGroupId, MAX_EDIT_CLIPS, U64};
use serde::{Deserialize, Deserializer};

pub(super) fn valid(clips: &[U64], minimum: usize) -> bool {
    (minimum..=MAX_EDIT_CLIPS).contains(&clips.len())
        && clips
            .iter()
            .enumerate()
            .all(|(index, id)| id.0 != 0 && !clips[..index].contains(id))
}

pub(super) fn present_edit_link<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<ClipSyncGroupId>, D::Error> {
    ClipSyncGroupId::deserialize(deserializer).map(Some)
}

#[cfg(test)]
mod tests {
    use crate::automation::protocol::*;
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
    fn clip_link_wire_bounds_and_raw_identity_presence_are_independent_of_sync_group() {
        for (tag, minimum) in [("link_clips", 2), ("unlink_clips", 1)] {
            for clips in [
                (1..=minimum).map(U64).collect::<Vec<_>>(),
                (1..=64).map(U64).collect(),
                vec![U64(u64::MAX), U64(1)],
            ] {
                let wire = json!({"edit":tag,"clips":clips});
                let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
                assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
                assert!(request(edit).validate().is_ok());
            }
            for clips in [
                vec![],
                vec![U64(0), U64(1)],
                vec![U64(1), U64(1)],
                (1..=65).map(U64).collect(),
            ] {
                let edit = serde_json::from_value(json!({"edit":tag,"clips":clips})).unwrap();
                assert_eq!(
                    request(edit).validate().unwrap_err().code,
                    Code::InvalidRequest
                );
            }
            if minimum == 2 {
                assert_eq!(
                    request(Edit::LinkClips {
                        clips: vec![U64(1)]
                    })
                    .validate()
                    .unwrap_err()
                    .code,
                    Code::InvalidRequest
                );
            }
            for malformed in [
                json!({"edit":tag}),
                json!({"edit":tag,"clips":null}),
                json!({"edit":tag,"clips":[1,"2"]}),
                json!({"edit":tag,"clips":["01","2"]}),
                json!({"edit":tag,"clips":["-1","2"]}),
                json!({"edit":tag,"clips":["18446744073709551616","2"]}),
                json!({"edit":tag,"clips":["1","2"],"link":"3"}),
                json!({"edit":tag,"clips":["1","2"],"sync_group":null}),
            ] {
                assert!(serde_json::from_value::<Edit>(malformed).is_err());
            }
        }
        for sync in [json!(null), json!("0"), json!("18446744073709551615")] {
            let legacy = json!({"sync_group":sync});
            let old: ClipSyncIdentity = serde_json::from_value(legacy.clone()).unwrap();
            assert_eq!(old.edit_link, None);
            assert_eq!(old.auto_sync_disabled, None);
            assert_eq!(serde_json::to_value(old).unwrap(), legacy);
            for (link, expected) in [
                (json!(null), ClipSyncGroupId::None),
                (json!("0"), ClipSyncGroupId::Id(U64(0))),
                (
                    json!("18446744073709551615"),
                    ClipSyncGroupId::Id(U64(u64::MAX)),
                ),
            ] {
                for disabled in [false, true] {
                    let wire =
                        json!({"sync_group":sync,"edit_link":link,"auto_sync_disabled":disabled});
                    let saved: ClipSyncIdentity = serde_json::from_value(wire.clone()).unwrap();
                    assert_eq!(saved.edit_link, Some(expected));
                    assert_eq!(saved.auto_sync_disabled, Some(disabled));
                    assert_eq!(serde_json::to_value(saved).unwrap(), wire);
                }
            }
        }
        for malformed in [
            json!({"edit_link":null,"auto_sync_disabled":false}),
            json!({"sync_group":null,"edit_link":0}),
            json!({"sync_group":null,"edit_link":"01"}),
            json!({"sync_group":null,"edit_link":"-1"}),
            json!({"sync_group":null,"auto_sync_disabled":"false"}),
            json!({"sync_group":null,"partners":[]}),
        ] {
            assert!(serde_json::from_value::<ClipSyncIdentity>(malformed).is_err());
        }
        for (result, wire) in [
            (
                EditResult::LinkClips {
                    link: U64(8),
                    clips: vec![U64(7), U64(2)],
                },
                json!({"edit":"link_clips","link":"8","clips":["7","2"]}),
            ),
            (
                EditResult::UnlinkClips {
                    clips: vec![U64(7), U64(2)],
                },
                json!({"edit":"unlink_clips","clips":["7","2"]}),
            ),
        ] {
            assert_eq!(serde_json::to_value(&result).unwrap(), wire);
            assert_eq!(serde_json::from_value::<EditResult>(wire).unwrap(), result);
        }
        for tag in ["link_clips", "unlink_clips"] {
            assert!(
                Capabilities::default()
                    .batch_edits
                    .iter()
                    .any(|name| name == tag)
            );
        }
    }
}
