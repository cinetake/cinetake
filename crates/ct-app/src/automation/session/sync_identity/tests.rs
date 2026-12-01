use super::*;
use crate::automation::protocol::ClipInfo;
use ct_model::{ClipSource, EditLinkId, LinkId, SyncGroupId, Time};
use serde_json::json;

#[test]
fn saved_sync_identity_requires_explicit_nullable_id_and_preserves_raw_zero_and_max() {
    let old = json!({"id":"1","track":"1","track_index":"0","locked":false,
        "name":null,"name_truncated":false,"start":"0","duration":"352800000"});
    let row: ClipInfo = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(row.sync_identity, None, "older omission is unavailable");
    assert_eq!(serde_json::to_value(row).unwrap(), old);
    for wire in [
        json!({"sync_group":null}),
        json!({"sync_group":"0"}),
        json!({"sync_group":"9007199254740993"}),
        json!({"sync_group":"18446744073709551615"}),
    ] {
        let summary: ClipSyncIdentity = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(summary).unwrap(), wire);
    }
    for bad in [
        json!({}),
        json!({"sync_group":0}),
        json!({"sync_group":"01"}),
        json!({"sync_group":"-1"}),
        json!({"sync_group":"18446744073709551616"}),
        json!({"sync_group":null,"partners":[]}),
    ] {
        assert!(serde_json::from_value::<ClipSyncIdentity>(bad).is_err());
    }
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(1000),
        ClipSource::Color([0; 4]),
        Time::ZERO,
        None,
    );
    clip.link = Some(LinkId(19));
    clip.edit_link = Some(EditLinkId(23));
    clip.auto_sync_disabled = true;
    for (stored, expected) in [
        (None, ClipSyncGroupId::None),
        (Some(SyncGroupId(0)), ClipSyncGroupId::Id(U64(0))),
        (
            Some(SyncGroupId(u64::MAX)),
            ClipSyncGroupId::Id(U64(u64::MAX)),
        ),
    ] {
        clip.sync_group = stored;
        let before = clip.clone();
        assert_eq!(
            inspect(&clip),
            ClipSyncIdentity {
                sync_group: expected,
                edit_link: Some(ClipSyncGroupId::Id(U64(23))),
                auto_sync_disabled: Some(true),
            }
        );
        assert_eq!(
            clip, before,
            "no inference from source/link/edit_link/auto-sync or hidden write"
        );
    }
}
