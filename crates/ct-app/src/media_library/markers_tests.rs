use super::*;
use ct_model::cursor::RecordingMarker;

fn info() -> MediaInfo {
    MediaInfo {
        duration: Time::from_seconds(3.0),
        container: "matroska".into(),
        video: Vec::new(),
        audio: Vec::new(),
        file_size: 1,
        is_still_image: false,
    }
}

#[test]
fn explicit_sidecar_recovery_waits_and_rejects_stale_results() {
    let (jobs, queued) = unbounded();
    let (tx, results) = unbounded();
    let mut library = MediaLibrary {
        cache: Default::default(),
        entries: Vec::new(),
        next_id: 1,
        reserved_ids: Default::default(),
        jobs,
        results,
        cancel: Arc::new(AtomicBool::new(false)),
        ready: Vec::new(),
        next_generation: 3,
        settling: 0,
    };
    let ctx = Context::default();
    let explicit = PathBuf::from("external-recording-log.ctcursor");
    let screen = PathBuf::from("recorded.mkv");
    let guessed = PathBuf::from("guessed.ctcursor");
    let id = library.import([screen.clone()])[0];
    assert!(matches!(queued.try_recv(), Ok(Job::Probe(..))));
    let generation = library.get(id).unwrap().generation;
    tx.send((
        generation,
        JobResult::Probed(id, Ok((info(), Some(guessed.clone())))),
    ))
    .unwrap();
    library.poll(&ctx);
    assert!(library.is_busy());
    assert!(matches!(queued.try_recv(), Ok(Job::Markers(_, _, path)) if path == guessed));
    assert!(
        library
            .import_recording(screen, explicit.clone())
            .is_empty()
    );
    assert_eq!(library.take_ready()[0].cursor.as_ref(), Some(&explicit));
    assert!(matches!(queued.try_recv(), Ok(Job::Markers(_, _, path)) if path == explicit));
    tx.send((
        generation,
        JobResult::Markers(id, Err("old log".into()), guessed),
    ))
    .unwrap();
    library.poll(&ctx);
    assert!(library.is_busy());
    assert_eq!(library.get(id).unwrap().status, EntryStatus::Analyzing);
    tx.send((
        generation - 1,
        JobResult::Markers(id, Ok((Vec::new(), Default::default())), explicit.clone()),
    ))
    .unwrap();
    library.poll(&ctx);
    assert!(
        library.is_busy(),
        "an old sidecar result cannot settle recovery"
    );
    let markers = vec![RecordingMarker {
        t: Time::from_seconds(8.0),
        label: "Beyond partial recording".into(),
    }];
    tx.send((
        generation,
        JobResult::Markers(
            id,
            Ok((markers.clone(), Default::default())),
            explicit.clone(),
        ),
    ))
    .unwrap();
    library.poll(&ctx);
    assert!(!library.is_busy());
    assert_eq!(
        library.get(id).unwrap().recording_markers,
        markers,
        "source times are not clamped to the media end"
    );
    assert!(library.get(id).unwrap().recording_marker_error.is_none());

    let mut project = Project::default();
    project.media.push(MediaItem {
        id,
        path: std::env::current_exe().unwrap(),
        name: "Reloaded".into(),
        info: info(),
        cursor: Some(explicit.clone()),
        provenance: None,
    });
    library.reset_for(&project);
    assert!(
        library.is_busy(),
        "opening a project recovers metadata before placement is ready"
    );
    assert!(matches!(queued.try_recv(), Ok(Job::Markers(_, _, path)) if path == explicit));
    let reloaded = library.get(id).unwrap().generation;
    tx.send((
        generation,
        JobResult::Markers(id, Ok((Vec::new(), Default::default())), explicit.clone()),
    ))
    .unwrap();
    library.poll(&ctx);
    assert!(library.is_busy());
    tx.send((
        reloaded,
        JobResult::Markers(
            id,
            Ok((markers.clone(), Default::default())),
            explicit.clone(),
        ),
    ))
    .unwrap();
    library.poll(&ctx);
    assert!(!library.is_busy());
    assert_eq!(library.get(id).unwrap().recording_markers, markers);
}

#[test]
fn marker_recovery_errors_settle_and_remain_observable() {
    let (jobs, _queued) = unbounded();
    let (tx, results) = unbounded();
    let mut library = MediaLibrary {
        cache: Default::default(),
        entries: Vec::new(),
        next_id: 1,
        reserved_ids: Default::default(),
        jobs,
        results,
        cancel: Arc::new(AtomicBool::new(false)),
        ready: Vec::new(),
        next_generation: 0,
        settling: 0,
    };
    let ctx = Context::default();
    let id = library.import_recording("recorded.mkv".into(), "missing.ctcursor".into())[0];
    let generation = library.get(id).unwrap().generation;
    tx.send((generation, JobResult::Probed(id, Ok((info(), None)))))
        .unwrap();
    library.poll(&ctx);
    tx.send((
        generation,
        JobResult::Markers(id, Err("missing file".into()), "missing.ctcursor".into()),
    ))
    .unwrap();
    library.poll(&ctx);
    let entry = library.get(id).unwrap();
    assert_eq!(entry.status, EntryStatus::Ready);
    assert_eq!(
        entry.recording_marker_error.as_deref(),
        Some("missing file")
    );
    assert!(!library.is_busy());
}
