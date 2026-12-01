//! Existing Project-to-library handoff with owned channels and no worker.
use super::*;
use crate::asset_library::selection::id_tests::{loaded_target, media};

#[test]
fn unpublished_model_media_owner_survives_actual_library_reset_reserve_and_import() {
    let owned = tempfile::tempdir().unwrap();
    let mut project = loaded_target(owned.path(), &[], 0, false);
    let pending_model = project.new_media_id();
    assert_eq!(pending_model, MediaId(1));
    let before = project.clone();
    let (jobs, queued) = unbounded();
    let (_results, receive) = unbounded();
    let mut library = MediaLibrary {
        cache: Default::default(),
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
    library.reset_for(&project);
    let generated = library.reserve_id(&project);
    assert_ne!(
        generated, pending_model,
        "library reused an unpublished model owner"
    );
    let path = owned.path().join("pending-probe.bmp");
    let imported = library.import([path.clone()]);
    assert_eq!(imported.len(), 1);
    assert_ne!(imported[0], pending_model);
    assert_ne!(imported[0], generated);
    assert!(generated.0 != 0 && imported[0].0 != 0);
    let pending_jobs: Vec<_> = queued.try_iter().collect();
    assert_eq!(pending_jobs.len(), 1);
    let Job::Probe(id, generation, actual_path) = &pending_jobs[0] else {
        panic!("probe only")
    };
    assert_eq!((*id, actual_path), (imported[0], &path));
    assert_eq!(library.get(*id).unwrap().generation(), *generation);
    assert_eq!(project, before);
    // Publish the already held model owner only after the runtime IDs exist.
    project.media.push(media(
        pending_model.0,
        owned.path().join("generated-owner.bmp"),
    ));
    library.sync(&project);
    assert_eq!(
        library.get(pending_model).unwrap().path,
        project.media[0].path
    );
    assert_eq!(library.get(imported[0]).unwrap().path, path);
    assert!(library.get(generated).is_none());
    project.validate_media_references().unwrap();
}
