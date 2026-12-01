//! Source-only MediaId diagnostic; execute unchanged production before repair.
use ct_model::matte::{Matte, MatteMode, MatteSource};
use ct_model::{
    Clip, ClipSource, Editor, Group, MediaId, MediaInfo, MediaItem, Project, Time, Timeline,
    VideoStreamInfo,
};
use std::{collections::BTreeSet, path::PathBuf};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

fn item(id: u64, path: PathBuf) -> MediaItem {
    MediaItem {
        id: MediaId(id),
        name: format!("generated-{id}"),
        path,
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
        cursor: None,
        provenance: None,
    }
}

fn missing_reference_project() -> Project {
    let mut project = Project::default();
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(1000),
                ClipSource::Media {
                    media: MediaId(1),
                    video_stream: Some(0),
                    audio_stream: None,
                },
                Time::ZERO,
                Some(ms(1000)),
            ),
        )
        .unwrap();
    let mut child = Timeline::with_tracks(1);
    let mut picture = Clip::new(
        Time::ZERO,
        ms(1000),
        ClipSource::Color([31, 63, 127, 255]),
        Time::ZERO,
        None,
    );
    picture.effects.matte = Some(Matte {
        source: MatteSource::Media(MediaId(2)),
        mode: MatteMode::Alpha,
    });
    child.insert_clip(0, picture).unwrap();
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                ms(1000),
                ms(1000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(ms(1000)),
            ),
        )
        .unwrap();
    project
}

struct Loaded {
    project: Project,
    path: PathBuf,
    bytes: Vec<u8>,
    directory: tempfile::TempDir,
}

impl Loaded {
    fn new(ids: &[u64], counter: Option<u64>, missing: bool) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let mut project = if missing {
            missing_reference_project()
        } else {
            Project::default()
        };
        for id in ids {
            project
                .media
                .push(item(*id, directory.path().join(format!("absent-{id}.bmp"))));
        }
        project.timeline.validate().unwrap();
        let mut value: serde_json::Value =
            serde_json::from_str(&project.to_json(None).unwrap()).unwrap();
        if let Some(counter) = counter {
            value["next_media_id"] = counter.into();
        } else {
            value
                .as_object_mut()
                .unwrap()
                .remove("next_media_id")
                .unwrap();
        }
        let bytes = serde_json::to_vec_pretty(&value).unwrap();
        if let Some(archive) = std::env::var_os("CT_MEDIA_ID_TEST_INPUTS") {
            use std::io::Write;
            std::fs::create_dir_all(&archive).unwrap();
            let mut retained = tempfile::NamedTempFile::new_in(archive).unwrap();
            retained.write_all(&bytes).unwrap();
            retained.keep().unwrap();
        }
        let path = directory.path().join("generated.ctproj");
        std::fs::write(&path, &bytes).unwrap();
        let loaded = Project::load(&path).unwrap();
        assert_eq!(loaded.media, project.media);
        assert_eq!(loaded.timeline, project.timeline);
        assert!(loaded.media.iter().all(|media| !media.path.exists()));
        let result = Self {
            project: loaded,
            path,
            bytes,
            directory,
        };
        result.unchanged_file();
        result
    }

    fn unchanged_file(&self) {
        assert_eq!(std::fs::read(&self.path).unwrap(), self.bytes);
    }
    fn path(&self, name: &str) -> PathBuf {
        self.directory.path().join(name)
    }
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

fn allocate_pair(fixture: &Loaded, first_max: bool) {
    let before = &fixture.project;
    let occupied: BTreeSet<_> = before.media.iter().map(|media| media.id).collect();
    let mut editor = Editor::new(before.clone());
    let a_path = fixture.path("new-a.bmp");
    let b_path = fixture.path("new-b.bmp");
    let ids = editor
        .apply("Allocate two imported media owners", |project| {
            let a = project.new_media_id();
            if first_max {
                assert_eq!(a, MediaId(u64::MAX));
            }
            let b = project.new_media_id();
            assert_ne!(a, b, "pending media owners must not alias");
            for id in [a, b] {
                assert_ne!(id, MediaId(0));
                assert!(
                    !occupied.contains(&id),
                    "new media ID aliases an existing item"
                );
            }
            project.media.push(item(a.0, a_path.clone()));
            project.media.push(item(b.0, b_path.clone()));
            Ok::<_, ()>((a, b))
        })
        .unwrap();
    assert_eq!(&editor.project().media[..before.media.len()], &before.media);
    assert_eq!(editor.project().timeline, before.timeline);
    assert_eq!(editor.project().media(ids.0).unwrap().path, a_path);
    assert_eq!(editor.project().media(ids.1).unwrap().path, b_path);
    editor.project().validate_media_references().unwrap();
    history(&mut editor, before);
    fixture.unchanged_file();
}

#[test]
fn accepted_zero_max_media_and_ordinary_pending_sequence_control() {
    let fixture = Loaded::new(&[0, 1, u64::MAX], None, false);
    fixture.project.validate_media_references().unwrap();
    let json = fixture.project.to_json(None).unwrap();
    assert_eq!(Project::from_json(&json, None).unwrap(), fixture.project);
    let mut ordinary = Project::default();
    assert_eq!(ordinary.new_media_id(), MediaId(1));
    assert_eq!(ordinary.new_media_id(), MediaId(2));
    assert_eq!(ordinary.new_media_id(), MediaId(3));
    fixture.unchanged_file();
}

#[test]
fn zero_media_cursor_after_listed_max_keeps_two_pending_owners_distinct() {
    allocate_pair(&Loaded::new(&[0, 1, u64::MAX], Some(0), false), false);
}

#[test]
fn persisted_max_media_cursor_with_modest_items_can_allocate_again() {
    allocate_pair(&Loaded::new(&[0, 1, 5], Some(u64::MAX), false), false);
}

#[test]
fn final_free_max_media_id_and_the_next_owner_are_both_usable() {
    allocate_pair(
        &Loaded::new(&[0, 1, u64::MAX - 1], Some(u64::MAX - 1), false),
        true,
    );
}

#[test]
fn stale_nonzero_media_cursor_cannot_alias_an_existing_item() {
    allocate_pair(&Loaded::new(&[0, 2, 7], Some(1), false), false);
}

#[test]
fn new_media_cannot_capture_accepted_missing_source_or_nested_matte_owners() {
    let fixture = Loaded::new(&[], Some(0), true);
    let before = &fixture.project;
    assert!(
        before.validate_media_references().is_err(),
        "intentional recoverable missing references"
    );
    assert!(before.is_media_used(MediaId(1)) && before.is_media_used(MediaId(2)));
    let mut editor = Editor::new(before.clone());
    let ids = editor
        .apply("Import unrelated metadata", |project| {
            let a = project.new_media_id();
            let b = project.new_media_id();
            assert_ne!(a, b);
            for id in [a, b] {
                assert!(
                    ![0, 1, 2].contains(&id.0),
                    "fresh media captured an unresolved original reference"
                );
            }
            project
                .media
                .push(item(a.0, fixture.path("unrelated-a.bmp")));
            project
                .media
                .push(item(b.0, fixture.path("unrelated-b.bmp")));
            Ok::<_, ()>((a, b))
        })
        .unwrap();
    assert_eq!(editor.project().timeline, before.timeline);
    assert!(editor.project().media(MediaId(1)).is_none());
    assert!(editor.project().media(MediaId(2)).is_none());
    for id in [ids.0, ids.1] {
        assert!(!editor.project().is_media_used(id));
    }
    assert!(editor.project().validate_media_references().is_err());
    history(&mut editor, before);
    fixture.unchanged_file();
}
