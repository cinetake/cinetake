//! Copy only this requested clip's stored identity; no relation/source lookup.
use super::{ClipSyncGroupId, ClipSyncIdentity, U64};
use ct_model::Clip;

pub(super) fn inspect(clip: &Clip) -> ClipSyncIdentity {
    ClipSyncIdentity {
        sync_group: clip
            .sync_group
            .map_or(ClipSyncGroupId::None, |id| ClipSyncGroupId::Id(U64(id.0))),
        edit_link: Some(
            clip.edit_link
                .map_or(ClipSyncGroupId::None, |id| ClipSyncGroupId::Id(U64(id.0))),
        ),
        auto_sync_disabled: Some(clip.auto_sync_disabled),
    }
}

#[cfg(test)]
#[path = "sync_identity/tests.rs"]
mod tests;

#[cfg(test)]
mod edit_link_tests {
    use super::*;
    use ct_model::{ClipSource, EditLinkId, LinkId, SyncGroupId, Time};

    #[test]
    fn raw_edit_link_read_copies_only_stored_fields_including_zero_and_absent() {
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_millis(1000),
            ClipSource::Color([0; 4]),
            Time::ZERO,
            None,
        );
        clip.link = Some(LinkId(31));
        clip.sync_group = Some(SyncGroupId(77));
        for (link, expected) in [
            (None, ClipSyncGroupId::None),
            (Some(EditLinkId(0)), ClipSyncGroupId::Id(U64(0))),
            (
                Some(EditLinkId(u64::MAX)),
                ClipSyncGroupId::Id(U64(u64::MAX)),
            ),
        ] {
            for disabled in [false, true] {
                clip.edit_link = link;
                clip.auto_sync_disabled = disabled;
                let before = clip.clone();
                let actual = inspect(&clip);
                assert_eq!(actual.sync_group, ClipSyncGroupId::Id(U64(77)));
                assert_eq!(actual.edit_link, Some(expected));
                assert_eq!(actual.auto_sync_disabled, Some(disabled));
                assert_eq!(clip, before);
            }
        }
    }
}
