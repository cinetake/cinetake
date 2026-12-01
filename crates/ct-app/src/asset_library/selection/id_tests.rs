//! Generated metadata acceptance for the actual reusable-asset insertion path.
use super::*;
use ct_model::matte::{Matte, MatteMode};
use ct_model::{Editor, MediaId, MediaInfo, MediaItem, Timeline, VideoStreamInfo};
use std::{collections::BTreeSet, path::Path};

pub(crate) fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

pub(crate) fn media(id: u64, path: std::path::PathBuf) -> MediaItem {
    MediaItem {
        id: MediaId(id),
        path,
        name: format!("media-{id}"),
        cursor: None,
        info: MediaInfo {
            duration: Time::ZERO,
            container: "bmp".into(),
            file_size: 78,
            is_still_image: true,
            audio: vec![],
            video: vec![VideoStreamInfo {
                index: 0,
                width: 4,
                height: 2,
                frame_rate: None,
                codec: "bmp".into(),
                pixel_format: "bgr24".into(),
                rotation: 0,
                bit_rate: None,
                title: None,
            }],
        },
        provenance: None,
    }
}

pub(crate) fn picture(start: i64) -> Clip {
    Clip::new(
        ms(start),
        ms(1000),
        ClipSource::Color([31, 63, 127, 255]),
        Time::ZERO,
        None,
    )
}

pub(crate) fn asset(root: &Path) -> Project {
    let mut project = Project::default();
    project.media = vec![
        media(11, root.join("asset-picture.bmp")),
        media(12, root.join("asset-matte.bmp")),
    ];
    let mut child = Timeline::with_tracks(1);
    let mut clip = Clip::new(
        Time::ZERO,
        ms(1000),
        ClipSource::Media {
            media: MediaId(11),
            video_stream: Some(0),
            audio_stream: None,
        },
        Time::ZERO,
        Some(ms(1000)),
    );
    clip.effects.matte = Some(Matte {
        source: MatteSource::Media(MediaId(12)),
        mode: MatteMode::Luma,
    });
    child.insert_clip(0, clip).unwrap();
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(1000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(ms(1000)),
            ),
        )
        .unwrap();
    project.validate_media_references().unwrap();
    Project::from_json(&project.to_json(None).unwrap(), None).unwrap()
}

pub(crate) fn loaded_target(root: &Path, ids: &[u64], counter: u64, missing: bool) -> Project {
    let mut project = Project::default();
    project.media = ids
        .iter()
        .map(|id| media(*id, root.join(format!("old-{id}.bmp"))))
        .collect();
    let mut clip = picture(0);
    if missing {
        clip.source = ClipSource::Media {
            media: MediaId(1),
            video_stream: Some(0),
            audio_stream: None,
        };
        clip.source_len = Some(ms(1000));
        let mut child = Timeline::with_tracks(1);
        let mut matte = picture(0);
        matte.effects.matte = Some(Matte {
            source: MatteSource::Media(MediaId(2)),
            mode: MatteMode::Alpha,
        });
        child.insert_clip(0, matte).unwrap();
        project
            .timeline
            .insert_clip(
                1,
                Clip::new(
                    Time::ZERO,
                    ms(1000),
                    ClipSource::Group(Box::new(Group::new(child))),
                    Time::ZERO,
                    Some(ms(1000)),
                ),
            )
            .unwrap();
    }
    project.timeline.insert_clip(0, clip).unwrap();
    let mut json: serde_json::Value =
        serde_json::from_str(&project.to_json(None).unwrap()).unwrap();
    json["next_media_id"] = counter.into();
    Project::from_json(&serde_json::to_string(&json).unwrap(), None).unwrap()
}

pub(crate) fn assert_inserted(
    project: &Project,
    before: &Project,
    asset: &Project,
    wrapper: ClipId,
    forbidden: &[MediaId],
) {
    assert_eq!(project.media.len(), before.media.len() + 2);
    assert_eq!(&project.media[..before.media.len()], &before.media);
    let imported = &project.media[before.media.len()..];
    assert_ne!(imported[0].id, imported[1].id);
    for (actual, old) in imported.iter().zip(&asset.media) {
        assert_ne!(actual.id, MediaId(0));
        assert!(
            !forbidden.contains(&actual.id),
            "asset import captured an existing or pending owner"
        );
        let mut expected = old.clone();
        expected.id = actual.id;
        assert_eq!(actual, &expected);
    }
    let child = project.timeline.at_path(&[wrapper]).unwrap();
    let nested = child.tracks[0].clips[0].id;
    let leaf = &child.at_path(&[nested]).unwrap().tracks[0].clips[0];
    assert_eq!(leaf.source.media_id(), Some(imported[0].id));
    assert_eq!(
        leaf.effects.matte.unwrap().source,
        MatteSource::Media(imported[1].id)
    );
    assert_eq!(
        (leaf.start, leaf.duration, leaf.source_in),
        (Time::ZERO, ms(1000), Time::ZERO)
    );
    for old_track in &before.timeline.tracks {
        for old in &old_track.clips {
            assert_eq!(project.timeline.clip(old.id), Some(old));
        }
    }
    assert_eq!(project.timeline.markers, before.timeline.markers);
    assert_eq!(project.timeline.captions, before.timeline.captions);
    assert_eq!(project.settings, before.settings);
    let unique: BTreeSet<_> = project.media.iter().map(|item| item.id).collect();
    assert_eq!(unique.len(), project.media.len());
}

fn history(editor: &mut Editor, before: &Project) {
    let after = editor.project().clone();
    assert_eq!(editor.undo_id(), Some(1));
    assert!(editor.undo());
    assert_eq!(editor.project(), before);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.project(), &after);
    assert!(!editor.can_redo());
    assert_eq!(
        Project::from_json(&after.to_json(None).unwrap(), None).unwrap(),
        after
    );
}

fn insertion(ids: &[u64], counter: u64, missing: bool) {
    let owned = tempfile::tempdir().unwrap();
    let asset = asset(owned.path());
    let asset_before = asset.to_json(None).unwrap();
    let before = loaded_target(owned.path(), ids, counter, missing);
    let mut forbidden: Vec<_> = before.media.iter().map(|item| item.id).collect();
    if missing {
        forbidden.extend([MediaId(1), MediaId(2)]);
    }
    let mut editor = Editor::new(before.clone());
    let id = editor
        .apply("Insert generated asset", |project| {
            insert(project, &asset, "Generated", 0, ms(2000))
        })
        .unwrap();
    assert_inserted(editor.project(), &before, &asset, id, &forbidden);
    if missing {
        assert!(editor.project().media(MediaId(1)).is_none());
        assert!(editor.project().media(MediaId(2)).is_none());
        assert!(editor.project().validate_media_references().is_err());
    } else {
        editor.project().validate_media_references().unwrap();
    }
    history(&mut editor, &before);
    assert_eq!(asset.to_json(None).unwrap(), asset_before);
    assert_eq!(
        std::fs::read_dir(owned.path()).unwrap().count(),
        0,
        "metadata-only insertion writes no media"
    );
}

#[test]
fn actual_asset_insert_after_receiving_max_preserves_two_nested_media_maps() {
    insertion(&[0, 1, u64::MAX], 0, false);
}

#[test]
fn actual_asset_insert_after_stale_cursor_cannot_alias_receiving_media() {
    insertion(&[0, 2, 7], 1, false);
}

#[test]
fn actual_asset_insert_cannot_capture_missing_source_or_nested_matte() {
    insertion(&[], 0, true);
}

#[test]
fn pending_model_owner_and_late_asset_overlap_keep_exact_history_control() {
    let owned = tempfile::tempdir().unwrap();
    let asset = asset(owned.path());
    let asset_before = asset.clone();
    let mut before = loaded_target(owned.path(), &[], 0, false);
    let pending = before.new_media_id();
    assert_eq!(pending, MediaId(1));
    let mut editor = Editor::new(before.clone());
    let id = editor
        .apply("Insert after model reservation", |project| {
            insert(project, &asset, "First", 0, ms(2000))
        })
        .unwrap();
    assert_inserted(editor.project(), &before, &asset, id, &[pending]);
    history(&mut editor, &before);
    let after = editor.project().clone();
    let revision = editor.revision();
    let error = editor.apply("Overlapping asset", |project| {
        insert(project, &asset, "Rejected", 0, Time::ZERO)
    });
    assert_eq!(error, Err(EditError::Overlap));
    assert_eq!(editor.project(), &after);
    assert_eq!(editor.revision(), revision);
    assert_eq!(editor.undo_id(), Some(1));
    assert!(!editor.can_redo());
    let mut standalone = after.clone();
    assert_eq!(
        insert(
            &mut standalone,
            &asset,
            "Rejected standalone",
            0,
            Time::ZERO
        ),
        Err(EditError::Overlap)
    );
    assert_eq!(standalone, after);
    assert_eq!(asset, asset_before);
}
