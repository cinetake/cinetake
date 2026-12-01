//! The managed startup result boundary runs without opening a native source.

use super::*;
use crate::audio::AudioCaptureError;
use std::fs;
use std::io::ErrorKind;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use crate::recovery::startup_fixture::Fixture;

const FAILURE: &str = "exact requested loopback startup failure";

fn failure() -> Result<(), RecorderError> {
    Err(RecorderError::Audio(AudioCaptureError::Device(
        FAILURE.into(),
    )))
}

fn assert_original(result: Result<(), RecorderError>) {
    assert!(
        matches!(result, Err(RecorderError::Audio(AudioCaptureError::Device(detail))) if detail == FAILURE)
    );
}

#[test]
fn failed_empty_startup_preserves_its_error_and_lease_without_a_recovery_offer() {
    let fixture = Fixture::new("recorder-error");
    let session = fixture.registry.begin(&fixture.output).unwrap();
    let id = session.id().to_owned();
    assert_original(complete(&session, failure()));
    assert_eq!(
        fixture.registry.claim(&id).unwrap_err().kind(),
        ErrorKind::WouldBlock
    );
    assert!(!session.paths().media.exists());
    assert!(!session.paths().cursor.exists());
    assert!(!fixture.output.exists());
    drop(session);
    assert!(
        fixture.registry.discover().unwrap().is_empty(),
        "startup failed before any recoverable recording existed"
    );
    fixture.clean();
}

#[test]
fn a_successful_start_keeps_its_live_session_and_abandoned_drop_behavior() {
    let fixture = Fixture::new("recorder-success");
    let session = fixture.registry.begin(&fixture.output).unwrap();
    let id = session.id().to_owned();
    assert_eq!(complete(&session, Ok::<_, RecorderError>(42)).unwrap(), 42);
    assert_eq!(
        fixture.registry.claim(&id).unwrap_err().kind(),
        ErrorKind::WouldBlock
    );
    drop(session);
    let candidates = fixture.registry.discover().unwrap();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].id, id);
    fixture.clean();
}

#[test]
fn cleanup_failure_cannot_replace_the_original_source_error() {
    let fixture = Fixture::new("recorder-cleanup-error");
    let session = fixture.registry.begin(&fixture.output).unwrap();
    let journal = fixture
        .registry
        .root()
        .join(session.id())
        .join("journal.jsonl");
    let backup = journal.with_extension("saved");
    let bytes = fs::read(&journal).unwrap();
    fs::rename(&journal, &backup).unwrap();
    fs::create_dir(&journal).unwrap();
    assert_original(complete(&session, failure()));
    assert!(
        journal.is_dir(),
        "cancellation must never remove a foreign entry"
    );
    assert_eq!(fs::read(&backup).unwrap(), bytes);
    // Restore our injected metadata obstruction before discovery: this probes
    // unchanged lifecycle, rather than merely detecting unreadable metadata.
    fs::remove_dir(&journal).unwrap();
    fs::rename(&backup, &journal).unwrap();
    drop(session);
    assert_eq!(fixture.registry.discover().unwrap().len(), 1);
    fixture.clean();
}

#[test]
fn startup_resources_close_before_the_result_boundary_checks_for_evidence() {
    struct Resource {
        closed: Arc<AtomicBool>,
        path: std::path::PathBuf,
    }
    impl Drop for Resource {
        fn drop(&mut self) {
            fs::write(&self.path, b"Final owned artifact from resource close").unwrap();
            self.closed.store(true, Ordering::Release);
        }
    }
    fn failed_attempt(session: Session, closed: Arc<AtomicBool>) -> Result<(), RecorderError> {
        let _resource = Resource {
            closed,
            path: session.paths().cursor.clone(),
        };
        failure()
    }
    let fixture = Fixture::new("recorder-close");
    let session = fixture.registry.begin(&fixture.output).unwrap();
    let closed = Arc::new(AtomicBool::new(false));
    let started = failed_attempt(session.clone(), closed.clone());
    assert!(closed.load(Ordering::Acquire));
    assert_original(complete(&session, started));
    assert_eq!(
        fs::read(&session.paths().cursor).unwrap(),
        b"Final owned artifact from resource close"
    );
    drop(session);
    assert_eq!(fixture.registry.discover().unwrap().len(), 1);
    fixture.clean();
}
