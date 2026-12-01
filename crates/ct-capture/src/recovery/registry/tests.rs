use super::*;
use crate::recovery::startup_fixture::Fixture;
use std::fs;

fn only_registry_entry(registry: &Registry) -> PathBuf {
    let mut entries = fs::read_dir(registry.root()).unwrap();
    let path = entries.next().unwrap().unwrap().path();
    assert!(entries.next().is_none());
    path
}

#[test]
fn failed_initial_journal_sync_cannot_publish_a_recovery_offer() {
    let fixture = Fixture::new("initial-journal-sync");
    let error = fixture
        .registry
        .begin_with(&fixture.output, |_| {
            let dir = only_registry_entry(&fixture.registry);
            let id = dir.file_name().unwrap().to_str().unwrap();
            assert!(!dir.join(DESCRIPTOR).exists());
            assert_eq!(
                fixture.registry.claim(id).unwrap_err().kind(),
                io::ErrorKind::WouldBlock
            );
            assert_eq!(storage::read_state(&dir)?.stage, Stage::Recording);
            Err(io::Error::other("owned initial journal sync failure"))
        })
        .unwrap_err();

    assert_eq!(error.to_string(), "owned initial journal sync failure");
    let dir = only_registry_entry(&fixture.registry);
    assert!(!dir.join(DESCRIPTOR).exists());
    assert!(dir.join(JOURNAL).is_file());
    assert!(!fixture.output.exists());
    let restarted = Registry::new(fixture.registry.root().to_owned());
    assert!(restarted.discover().unwrap().is_empty());
    fixture.clean();
}

#[test]
fn descriptor_publication_collision_preserves_both_the_destination_and_preparation() {
    let fixture = Fixture::new("initial-descriptor-collision");
    let error = fixture
        .registry
        .begin_with(&fixture.output, |journal| {
            journal.sync_all()?;
            fs::write(
                only_registry_entry(&fixture.registry).join(DESCRIPTOR),
                b"foreign descriptor",
            )
        })
        .unwrap_err();

    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    let dir = only_registry_entry(&fixture.registry);
    assert_eq!(
        fs::read(dir.join(DESCRIPTOR)).unwrap(),
        b"foreign descriptor"
    );
    assert_eq!(storage::read_state(&dir).unwrap().stage, Stage::Recording);
    let staged: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "tmp"))
        .collect();
    assert_eq!(staged.len(), 1);
    let descriptor: Descriptor = storage::read_json(&staged[0]).unwrap();
    assert_eq!(descriptor.output, fixture.output);
    assert!(!fixture.output.exists());
    fixture.clean();
}

#[test]
fn synced_descriptor_is_discoverable_after_retirement_even_if_metadata_later_breaks() {
    let fixture = Fixture::new("initial-discovery");
    let session = fixture.registry.begin(&fixture.output).unwrap();
    let id = session.id().to_owned();
    let dir = only_registry_entry(&fixture.registry);
    assert_eq!(
        storage::read_descriptor(&dir).unwrap().output,
        fixture.output
    );
    assert_eq!(storage::read_state(&dir).unwrap().stage, Stage::Recording);
    assert!(fixture.registry.discover().unwrap().is_empty());
    assert!(fs::read_dir(&dir).unwrap().all(|entry| {
        entry
            .unwrap()
            .path()
            .extension()
            .is_none_or(|ext| ext != "tmp")
    }));

    drop(session);
    let restarted = Registry::new(fixture.registry.root().to_owned());
    let candidates = restarted.discover().unwrap();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].id, id);
    assert_eq!(candidates[0].output, fixture.output);
    assert_eq!(candidates[0].state, RecoveryState::Interrupted);

    fs::write(dir.join(JOURNAL), b"owned torn journal").unwrap();
    let candidates = restarted.discover().unwrap();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].id, id);
    assert!(matches!(candidates[0].state, RecoveryState::Unavailable(_)));
    fixture.clean();
}
