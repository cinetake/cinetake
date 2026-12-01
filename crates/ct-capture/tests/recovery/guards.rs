use super::*;

#[test]
fn a_cursor_destination_race_preserves_the_prepared_media_and_recovers_to_a_fresh_pair() {
    let directory = Directory::new("prepared");
    let registry = directory.registry();
    let output = directory.0.join("output.mkv");
    let session = registry.begin(&output).unwrap();
    let id = session.id().to_owned();
    let (video, audio) = streams();
    let mut writer = MediaWriter::create_recording(&session.paths().media, &video, &audio).unwrap();
    write_samples(&mut writer);
    writer.finish().unwrap();
    cursor(&session.paths().cursor, false);
    let source = fs::read(&session.paths().media).unwrap();
    let existing_cursor = output.with_extension("ctcursor");
    fs::write(&existing_cursor, b"someone else's sidecar").unwrap();
    assert!(session.finish().is_err());
    assert_eq!(
        fs::read(&output).unwrap(),
        source,
        "the first publication already succeeded"
    );
    assert_eq!(
        fs::read(&existing_cursor).unwrap(),
        b"someone else's sidecar"
    );
    drop(session);
    assert_eq!(
        registry.discover().unwrap()[0].state,
        RecoveryState::Interrupted
    );
    let session = registry.claim(&id).unwrap();
    let recovered = session.recover(&AtomicBool::new(false)).unwrap();
    assert_ne!(recovered.path, output);
    assert!(recovered.cursor_path.as_ref().unwrap().is_file());
    assert_eq!(fs::read(&output).unwrap(), source);
    assert_eq!(fs::read(&session.paths().media).unwrap(), source);
    assert_eq!(
        fs::read(&existing_cursor).unwrap(),
        b"someone else's sidecar"
    );
}

#[test]
fn packet_repair_never_overwrites_and_failure_preserves_the_corrupt_source() {
    let directory = Directory::new("invalid-media");
    let source = directory.0.join("bad.mkv");
    let destination = directory.0.join("keep.mkv");
    fs::write(&source, b"invalid source retained for inspection").unwrap();
    fs::write(&destination, b"existing media").unwrap();
    assert!(ct_media::repair_recording(&source, &destination, &AtomicBool::new(false)).is_err());
    assert_eq!(fs::read(&destination).unwrap(), b"existing media");
    let new = directory.0.join("new.mkv");
    assert!(ct_media::repair_recording(&source, &new, &AtomicBool::new(false)).is_err());
    assert!(!new.exists());
    assert_eq!(
        fs::read(source).unwrap(),
        b"invalid source retained for inspection"
    );
}

#[test]
fn explicit_discard_requires_actual_file_removal_and_drop_does_not_discard() {
    let directory = Directory::new("discard");
    let registry = directory.registry();
    let session = registry.begin(&directory.0.join("output.mkv")).unwrap();
    let id = session.id().to_owned();
    fs::write(&session.paths().media, b"captured bytes").unwrap();
    assert!(session.discard().is_err());
    drop(session);
    assert_eq!(registry.discover().unwrap().len(), 1);
    let session = registry.claim(&id).unwrap();
    assert_eq!(fs::read(&session.paths().media).unwrap(), b"captured bytes");
    fs::remove_file(&session.paths().media).unwrap();
    session.discard().unwrap();
    drop(session);
    assert!(registry.discover().unwrap().is_empty());
}

#[test]
fn normal_acknowledgement_releases_private_staging_but_keeps_published_media() {
    let directory = Directory::new("normal-cleanup");
    let registry = directory.registry();
    let session = registry.begin(&directory.0.join("output.mkv")).unwrap();
    let paths = session.paths().clone();
    let (video, audio) = streams();
    let mut writer = MediaWriter::create_recording(&paths.media, &video, &audio).unwrap();
    write_samples(&mut writer);
    writer.finish().unwrap();
    cursor(&paths.cursor, false);
    let published = session.finish().unwrap();
    let media = fs::read(&published.path).unwrap();
    let cursor = fs::read(published.cursor_path.as_ref().unwrap()).unwrap();
    published.acknowledge().unwrap();
    assert!(
        !paths.media.exists(),
        "healthy staging must not hold hidden disk usage after acknowledgment"
    );
    assert!(!paths.cursor.exists());
    assert!(
        !paths.media.parent().unwrap().exists(),
        "the emptied staging folder must not stay beside the user's recordings"
    );
    assert_eq!(fs::read(&published.path).unwrap(), media);
    assert_eq!(
        fs::read(published.cursor_path.as_ref().unwrap()).unwrap(),
        cursor
    );
    published.acknowledge().unwrap();
}

#[test]
fn acknowledgement_of_an_abandoned_recovered_recording_keeps_its_originals() {
    let directory = Directory::new("retained-original");
    let registry = directory.registry();
    let session = registry.begin(&directory.0.join("output.mkv")).unwrap();
    let id = session.id().to_owned();
    let paths = session.paths().clone();
    let (video, audio) = streams();
    let mut writer = MediaWriter::create_recording(&paths.media, &video, &audio).unwrap();
    write_samples(&mut writer);
    writer.finish().unwrap();
    cursor(&paths.cursor, true);
    let media = fs::read(&paths.media).unwrap();
    let cursor = fs::read(&paths.cursor).unwrap();
    drop(session);
    let session = registry.claim(&id).unwrap();
    let published = session.recover(&AtomicBool::new(false)).unwrap();
    published.acknowledge().unwrap();
    assert_eq!(fs::read(paths.media).unwrap(), media);
    assert_eq!(fs::read(paths.cursor).unwrap(), cursor);
}
