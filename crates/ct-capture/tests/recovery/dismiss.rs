use super::*;

#[test]
fn dismissal_persists_without_changing_originals_or_other_offers() {
    let directory = Directory::new("dismiss");
    let registry = directory.registry();
    let session = registry.begin(&directory.0.join("broken.mkv")).unwrap();
    let id = session.id().to_owned();
    let paths = session.paths().clone();
    fs::write(&paths.media, b"unrecoverable media").unwrap();
    fs::write(&paths.cursor, b"original cursor").unwrap();
    let journal = registry.root().join(&id).join("journal.jsonl");
    let original_journal = fs::read(&journal).unwrap();
    drop(session);
    let other = registry.begin(&directory.0.join("other.mkv")).unwrap();
    let other_id = other.id().to_owned();
    drop(other);
    assert_eq!(registry.discover().unwrap().len(), 2);

    registry.dismiss(&id).unwrap();
    registry.dismiss(&id).unwrap();
    let restarted = Registry::new(registry.root().to_owned());
    let offers = restarted.discover().unwrap();
    assert_eq!(offers.len(), 1);
    assert_eq!(offers[0].id, other_id);
    assert_eq!(fs::read(&paths.media).unwrap(), b"unrecoverable media");
    assert_eq!(fs::read(&paths.cursor).unwrap(), b"original cursor");
    assert_eq!(fs::read(journal).unwrap(), original_journal);
}

#[test]
fn unavailable_metadata_can_be_dismissed_without_reading_or_repairing_it() {
    let directory = Directory::new("dismiss-unavailable");
    let registry = directory.registry();
    for file in ["session.json", "journal.jsonl", "lease"] {
        let session = registry
            .begin(&directory.0.join(format!("{file}.mkv")))
            .unwrap();
        let id = session.id().to_owned();
        drop(session);
        let path = registry.root().join(&id).join(file);
        if file == "lease" {
            fs::remove_file(&path).unwrap();
        } else {
            fs::write(&path, b"broken metadata").unwrap();
        }
        let offers = registry.discover().unwrap();
        assert_eq!(offers.len(), 1);
        assert!(matches!(offers[0].state, RecoveryState::Unavailable(_)));
        registry.dismiss(&id).unwrap();
        assert!(registry.discover().unwrap().is_empty());
        if file != "lease" {
            assert_eq!(fs::read(path).unwrap(), b"broken metadata");
        }
    }
}

#[test]
fn dismissal_rejects_active_sessions_and_invalid_identifiers() {
    let directory = Directory::new("dismiss-active");
    let registry = directory.registry();
    let session = registry.begin(&directory.0.join("active.mkv")).unwrap();
    let id = session.id().to_owned();
    assert_eq!(
        registry.dismiss(&id).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    for id in ["../outside", "", "deadbeef"] {
        assert!(registry.dismiss(id).is_err());
    }
    assert!(!registry.root().join(&id).join("dismissed").exists());
    drop(session);
    assert_eq!(registry.discover().unwrap().len(), 1);
}

#[test]
fn failed_dismissal_write_leaves_the_offer_discoverable() {
    let directory = Directory::new("dismiss-write-failure");
    let registry = directory.registry();
    let session = registry.begin(&directory.0.join("broken.mkv")).unwrap();
    let id = session.id().to_owned();
    drop(session);
    std::fs::create_dir(registry.root().join(&id).join("dismissed")).unwrap();
    assert!(registry.dismiss(&id).is_err());
    assert_eq!(registry.discover().unwrap()[0].id, id);
}
