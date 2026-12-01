//! Owned channel lifecycle controls. No worker, decoder, texture result or device.
use super::*;

#[test]
fn sync_observes_only_new_unresolved_recursive_references_before_import() {
    let mut h = Harness::new();
    let mut project = h.project(&[]);
    h.library.reset_for(&project);
    let mut child = Timeline::with_tracks(1);
    let mut source = Clip::new(
        ct_model::Time::ZERO,
        ms(1000),
        ClipSource::Media {
            media: MediaId(1),
            video_stream: Some(0),
            audio_stream: None,
        },
        ct_model::Time::ZERO,
        Some(ms(1000)),
    );
    source.effects.matte = Some(Matte {
        source: MatteSource::Media(MediaId(2)),
        mode: MatteMode::Alpha,
    });
    child.insert_clip(0, source).unwrap();
    child.tracks[0].locked = true;
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                ct_model::Time::ZERO,
                ms(1000),
                ClipSource::Group(Box::new(Group::new(child))),
                ct_model::Time::ZERO,
                Some(ms(1000)),
            ),
        )
        .unwrap();
    let original = project.to_json(None).unwrap();
    assert!(project.media.is_empty());
    assert!(project.validate_media_references().is_err());
    h.library.sync(&project);
    assert!(h.library.entries().is_empty());
    assert!(h.queued.is_empty());
    let path = h.path("after-unresolved-only-sync.bmp");
    let ids = h.library.import([path.clone()]);
    assert_eq!(ids.len(), 1);
    assert!(
        ![0, 1, 2].contains(&ids[0].0),
        "sync of reference-only changes lost global media ownership"
    );
    let queued: Vec<_> = h.queued.try_iter().collect();
    let [Job::Probe(id, generation, queued_path)] = queued.as_slice() else {
        panic!("exactly one Probe")
    };
    assert_eq!((*id, queued_path), (ids[0], &path));
    assert_eq!(h.library.get(*id).unwrap().generation(), *generation);
    assert_eq!(project.to_json(None).unwrap(), original);
    assert!(project.media(MediaId(1)).is_none() && project.media(MediaId(2)).is_none());
}

#[test]
fn failed_removed_and_taken_ready_ids_stay_reserved_across_cursor_wrap() {
    let mut h = Harness::new();
    let empty = h.project(&[]);
    h.library.reset_for(&empty);
    let paths = [h.path("failed.bmp"), h.path("taken-ready.bmp")];
    let imported = h.library.import(paths.clone());
    assert_eq!(imported, vec![MediaId(1), MediaId(2)]);
    let jobs: Vec<_> = h.queued.try_iter().collect();
    assert_eq!(jobs.len(), 2);
    for (index, job) in jobs.into_iter().enumerate() {
        let Job::Probe(id, generation, path) = job else {
            panic!("probe only")
        };
        assert_eq!((id, path), (imported[index], paths[index].clone()));
        let result = if index == 0 {
            Err("generated failure".to_owned())
        } else {
            Ok((info(), None))
        };
        h.results
            .send((generation, JobResult::Probed(id, result)))
            .unwrap();
    }
    h.library.poll(&Context::default());
    h.library.remove_failed(imported[0]);
    let ready = h.library.take_ready();
    assert_eq!(ready.len(), 1);
    assert_eq!(
        (ready[0].id, &ready[0].path, &ready[0].info),
        (imported[1], &paths[1], &info())
    );
    h.library
        .prepare_reimport(std::slice::from_ref(&paths[1]), &[]);
    assert!(
        h.library.entries().is_empty(),
        "both runtime entry payloads have been removed"
    );
    assert!(h.library.take_ready().is_empty());
    // Synthetic Probed adoption queued thumbnail work, which stays unexecuted.
    let _unexecuted_assets: Vec<_> = h.queued.try_iter().collect();
    let project = h.project(&[u64::MAX - 1]);
    h.library.sync(&project);
    assert!(h.queued.is_empty());
    let last = h.library.reserve_id(&project);
    assert_eq!(last, MediaId(u64::MAX));
    let later_path = h.path("after-wrap.bmp");
    let later = h.library.import([later_path.clone()]);
    assert_eq!(later.len(), 1);
    assert!(
        ![
            MediaId(0),
            imported[0],
            imported[1],
            last,
            MediaId(u64::MAX - 1)
        ]
        .contains(&later[0]),
        "entry removal or ready delivery discarded issued media authority"
    );
    let jobs: Vec<_> = h.queued.try_iter().collect();
    let [Job::Probe(id, _, path)] = jobs.as_slice() else {
        panic!("exactly one new Probe")
    };
    assert_eq!((*id, path), (later[0], &later_path));
    assert_eq!((ready[0].id, &ready[0].path), (MediaId(2), &paths[1]));
    assert_eq!(project.media.len(), 1);
}

#[test]
fn document_reset_releases_old_id_authority_but_rejects_old_generation_result() {
    let mut h = Harness::new();
    let project = h.project(&[]);
    h.library.reset_for(&project);
    let old_path = h.path("old-owner.bmp");
    assert_eq!(h.library.import([old_path]), vec![MediaId(1)]);
    assert_eq!(h.library.reserve_id(&project), MediaId(2));
    let Job::Probe(old_id, old_generation, _) = h.queued.try_recv().unwrap() else {
        panic!("old Probe")
    };
    h.library.reset_for(&project);
    let new_path = h.path("new-owner.bmp");
    assert_eq!(
        h.library.import([new_path.clone()]),
        vec![MediaId(1)],
        "new document starts a fresh reservation owner"
    );
    let Job::Probe(new_id, new_generation, actual_path) = h.queued.try_recv().unwrap() else {
        panic!("new Probe")
    };
    assert_eq!((new_id, &actual_path), (old_id, &new_path));
    assert_ne!(new_generation, old_generation);
    h.results
        .send((
            old_generation,
            JobResult::Probed(old_id, Ok((info(), None))),
        ))
        .unwrap();
    h.library.poll(&Context::default());
    assert!(
        h.library.take_ready().is_empty(),
        "old owner result must not become ready"
    );
    let entry = h.library.get(new_id).unwrap();
    assert_eq!(entry.path, new_path);
    assert_eq!(entry.generation(), new_generation);
    assert_eq!(entry.status, EntryStatus::Analyzing);
    assert!(entry.info.is_none());
    assert!(h.queued.is_empty(), "stale result queued no assets");
    let mut new_info = info();
    new_info.video[0].width = 8;
    new_info.file_size = 222;
    h.results
        .send((
            new_generation,
            JobResult::Probed(new_id, Ok((new_info.clone(), None))),
        ))
        .unwrap();
    h.library.poll(&Context::default());
    let ready = h.library.take_ready();
    assert_eq!(ready.len(), 1);
    assert_eq!(
        (ready[0].id, &ready[0].path, &ready[0].info),
        (new_id, &new_path, &new_info)
    );
    assert_eq!(
        h.library.get(new_id).unwrap().info.as_ref(),
        Some(&new_info)
    );
    assert_eq!(project.media.len(), 0);
}

#[test]
fn cloned_project_hands_off_all_pending_ids_before_library_hole_selection() {
    let mut h = Harness::new();
    let mut project = h.project(&[]);
    assert_eq!(project.new_media_id(), MediaId(1));
    assert_eq!(project.new_media_id(), MediaId(2));
    let before = project.to_json(None).unwrap();
    let mut branch = project.clone();
    branch
        .media
        .push(item(u64::MAX, h.path("listed-maximum.bmp")));
    h.library.reset_for(&branch);
    assert_eq!(
        h.library.reserve_id(&branch),
        MediaId(3),
        "Clone must transfer more than its last serialized cursor"
    );
    let imported = h.library.import([h.path("after-pending-handoff.bmp")]);
    assert_eq!(imported, vec![MediaId(4)]);
    assert_eq!(project.to_json(None).unwrap(), before);
    assert_eq!(branch.media.len(), 1);
    assert!(branch.media(MediaId(1)).is_none() && branch.media(MediaId(2)).is_none());
}

#[test]
fn reservation_observes_model_ids_issued_after_the_previous_reset() {
    let mut h = Harness::new();
    let mut project = h.project(&[]);
    h.library.reset_for(&project);
    assert_eq!(project.new_media_id(), MediaId(1));
    let before = project.to_json(None).unwrap();
    assert_eq!(h.library.reserve_id(&project), MediaId(2));
    assert_eq!(project.to_json(None).unwrap(), before);
    assert!(project.media.is_empty());
    assert!(h.library.entries().is_empty());
    assert!(h.queued.is_empty());
}
