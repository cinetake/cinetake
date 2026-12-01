//! Generated metadata and owned channels; no workers, decoding, GPU or devices.
use super::*;
use ct_model::matte::{Matte, MatteMode, MatteSource};
use ct_model::{Clip, ClipSource, Group, Timeline, VideoStreamInfo};
use std::collections::BTreeSet;

fn ms(value: i64) -> ct_model::Time {
    ct_model::Time::from_millis(value)
}

fn info() -> MediaInfo {
    MediaInfo {
        duration: ct_model::Time::ZERO,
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
    }
}

fn item(id: u64, path: PathBuf) -> MediaItem {
    MediaItem {
        id: MediaId(id),
        name: format!("saved-{id}"),
        path,
        info: info(),
        cursor: None,
        provenance: None,
    }
}

struct Harness {
    library: MediaLibrary,
    queued: Receiver<Job>,
    results: Sender<(u64, JobResult)>,
    directory: tempfile::TempDir,
}

impl Harness {
    fn new() -> Self {
        let (jobs, queued) = unbounded();
        let (results, receive) = unbounded();
        let library = MediaLibrary {
            cache: crate::media_cache::MediaCache::default(),
            entries: vec![],
            next_id: 1,
            reserved_ids: Default::default(),
            jobs,
            results: receive,
            cancel: Arc::new(AtomicBool::new(false)),
            ready: vec![],
            next_generation: 0,
            settling: 0,
        };
        Self {
            library,
            queued,
            results,
            directory: tempfile::tempdir().unwrap(),
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        let path = self.directory.path().join(name);
        assert!(!path.exists());
        path
    }

    fn project(&self, ids: &[u64]) -> Project {
        let mut project = Project::default();
        for id in ids {
            project
                .media
                .push(item(*id, self.path(&format!("absent-{id}.bmp"))));
        }
        let json = project.to_json(None).unwrap();
        let loaded = Project::from_json(&json, None).unwrap();
        loaded.validate_media_references().unwrap();
        loaded
    }

    fn assert_tracked(&self, project: &Project) {
        assert_eq!(self.library.entries().len(), project.media.len());
        for media in &project.media {
            let entry = self
                .library
                .get(media.id)
                .expect("each old media owner remains addressable");
            assert_eq!(entry.path, media.path);
            assert_eq!(entry.info.as_ref(), Some(&media.info));
            assert!(
                matches!(entry.status, EntryStatus::Failed(_)),
                "owned paths are deliberately absent"
            );
        }
        assert!(
            self.queued.is_empty(),
            "missing saved paths need no native jobs"
        );
    }
}

#[test]
fn accepted_max_media_library_reset_keeps_each_existing_owner_addressable() {
    let mut h = Harness::new();
    let project = h.project(&[0, 1, u64::MAX]);
    let before = project.to_json(None).unwrap();
    h.library.reset_for(&project);
    h.assert_tracked(&project);
    assert_eq!(project.to_json(None).unwrap(), before);
    let fresh = h.library.reserve_id(&project);
    assert!(![0, 1, u64::MAX].contains(&fresh.0));
    assert_eq!(project.to_json(None).unwrap(), before);
}

#[test]
fn actual_sync_tracks_new_max_media_without_replacing_the_old_entry() {
    let mut h = Harness::new();
    let mut project = h.project(&[4]);
    h.library.reset_for(&project);
    let generation = h.library.get(MediaId(4)).unwrap().generation();
    let added = item(u64::MAX, h.path("new-high.bmp"));
    project.media.push(added);
    let json = project.to_json(None).unwrap();
    let project = Project::from_json(&json, None).unwrap();
    h.library.sync(&project);
    h.assert_tracked(&project);
    assert_eq!(h.library.get(MediaId(4)).unwrap().generation(), generation);
    assert_eq!(project.to_json(None).unwrap(), json);
    let fresh = h.library.reserve_id(&project);
    assert!(![0, 4, u64::MAX].contains(&fresh.0));
}

#[test]
fn reserve_before_publish_and_import_share_safe_ids_across_the_last_u64_value() {
    let mut h = Harness::new();
    let project = h.project(&[0, 1, u64::MAX - 1]);
    let original = project.to_json(None).unwrap();
    h.library.reset_for(&project);
    h.assert_tracked(&project);
    let pending = h.library.reserve_id(&project);
    assert_eq!(
        pending,
        MediaId(u64::MAX),
        "the available final ID can be returned before moving the cursor"
    );
    let paths = [h.path("import-a.bmp"), h.path("import-b.bmp")];
    let imported = h.library.import(paths.clone());
    assert_eq!(imported.len(), 2);
    let next = h.library.reserve_id(&project);
    let values = [pending, imported[0], imported[1], next];
    assert_eq!(values.into_iter().collect::<BTreeSet<_>>().len(), 4);
    assert!(
        values
            .into_iter()
            .all(|id| ![0, 1, u64::MAX - 1].contains(&id.0))
    );
    let queued: Vec<_> = h.queued.try_iter().collect();
    assert_eq!(queued.len(), 2);
    for (index, job) in queued.into_iter().enumerate() {
        let Job::Probe(id, generation, path) = job else {
            panic!("expected only queued probe")
        };
        assert_eq!((id, &path), (imported[index], &paths[index]));
        assert_eq!(h.library.get(id).unwrap().generation(), generation);
        h.results
            .send((generation, JobResult::Probed(id, Ok((info(), None)))))
            .unwrap();
    }
    // This runs only result adoption. New thumbnail jobs stay on owned channels;
    // no worker or decoder exists in this harness.
    h.library.poll(&Context::default());
    let ready = h.library.take_ready();
    assert_eq!(ready.len(), 2);
    for (index, media) in ready.iter().enumerate() {
        assert_eq!(
            (media.id, &media.path, &media.info),
            (imported[index], &paths[index], &info())
        );
        assert_eq!(h.library.get(media.id).unwrap().path, paths[index]);
    }
    for media in &project.media {
        assert_eq!(h.library.get(media.id).unwrap().path, media.path);
    }
    assert_eq!(project.to_json(None).unwrap(), original);
    assert!(
        h.library.get(pending).is_none() && h.library.get(next).is_none(),
        "unpublished reservations have not become project entries"
    );
}

#[test]
fn reset_import_and_reserve_do_not_capture_missing_source_or_nested_matte_ids() {
    let mut h = Harness::new();
    let mut project = Project::default();
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                ct_model::Time::ZERO,
                ms(1000),
                ClipSource::Media {
                    media: MediaId(1),
                    video_stream: Some(0),
                    audio_stream: None,
                },
                ct_model::Time::ZERO,
                Some(ms(1000)),
            ),
        )
        .unwrap();
    let mut child = Timeline::with_tracks(1);
    let mut color = Clip::new(
        ct_model::Time::ZERO,
        ms(1000),
        ClipSource::Color([255; 4]),
        ct_model::Time::ZERO,
        None,
    );
    color.effects.matte = Some(Matte {
        source: MatteSource::Media(MediaId(2)),
        mode: MatteMode::Luma,
    });
    child.insert_clip(0, color).unwrap();
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                ms(1000),
                ms(1000),
                ClipSource::Group(Box::new(Group::new(child))),
                ct_model::Time::ZERO,
                Some(ms(1000)),
            ),
        )
        .unwrap();
    let json = project.to_json(None).unwrap();
    let project = Project::from_json(&json, None).unwrap();
    assert!(
        project.validate_media_references().is_err(),
        "intentional accepted missing references"
    );
    h.library.reset_for(&project);
    let path = h.path("unrelated.bmp");
    let imported = h.library.import([path]);
    assert_eq!(imported.len(), 1);
    assert!(
        ![0, 1, 2].contains(&imported[0].0),
        "import captured an unresolved project owner"
    );
    let pending = h.library.reserve_id(&project);
    assert!(![0, 1, 2, imported[0].0].contains(&pending.0));
    assert!(h.library.get(MediaId(1)).is_none() && h.library.get(MediaId(2)).is_none());
    assert_eq!(project.to_json(None).unwrap(), json);
    assert!(project.media(MediaId(1)).is_none() && project.media(MediaId(2)).is_none());
}

#[path = "id_tests/lifecycle.rs"]
mod lifecycle;
