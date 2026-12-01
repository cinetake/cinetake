//! Synthetic metadata only: no capture, codec or native input API.

use super::super::*;
use std::fs;
use std::io::ErrorKind;

use crate::recovery::startup_fixture::Fixture;

#[test]
fn explicit_empty_startup_cancellation_removes_the_offer_but_keeps_the_live_lease() {
    let fixture = Fixture::new("explicit");
    let session = fixture.registry.begin(&fixture.output).unwrap();
    let id = session.id().to_owned();
    let working = session.paths().media.parent().unwrap().to_owned();
    let cancelled = session.cancel_empty_startup().unwrap();
    assert_eq!(
        fixture.registry.claim(&id).unwrap_err().kind(),
        ErrorKind::WouldBlock
    );
    assert!(working.is_dir());
    assert!(fs::read_dir(&working).unwrap().next().is_none());
    assert!(!fixture.output.exists());
    assert!(!session.paths().media.exists());
    assert!(!session.paths().cursor.exists());
    drop(session);
    assert!(
        fixture.registry.discover().unwrap().is_empty(),
        "an explicitly failed empty startup must not offer impossible recovery"
    );
    assert!(cancelled);
    assert!(
        fixture
            .registry
            .root()
            .join(&id)
            .join("session.json")
            .is_file()
    );
    assert!(
        fixture
            .registry
            .root()
            .join(&id)
            .join("journal.jsonl")
            .is_file()
    );
    fixture.clean();
}

#[test]
fn ordinary_drop_and_reclaimed_empty_sessions_remain_interrupted_candidates() {
    let fixture = Fixture::new("abandoned");
    let session = fixture.registry.begin(&fixture.output).unwrap();
    let id = session.id().to_owned();
    drop(session);
    let candidates = fixture.registry.discover().unwrap();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].id, id);
    assert_eq!(candidates[0].state, RecoveryState::Interrupted);
    let reclaimed = fixture.registry.claim(&id).unwrap();
    assert!(!reclaimed.cancel_empty_startup().unwrap());
    drop(reclaimed);
    assert_eq!(fixture.registry.discover().unwrap(), candidates);
    fixture.clean();
}

#[test]
fn any_working_artifact_including_zero_length_or_unknown_data_prevents_cancellation() {
    for kind in 0..5 {
        let fixture = Fixture::new("artifacts");
        let session = fixture.registry.begin(&fixture.output).unwrap();
        let working = session.paths().media.parent().unwrap();
        let path = match kind {
            0 | 1 => session.paths().media.clone(),
            2 => session.paths().cursor.clone(),
            3 => working.join("foreign.keep"),
            _ => working.join("unknown-directory"),
        };
        let bytes: &[u8] = if kind == 0 {
            b""
        } else {
            b"Retained recording evidence"
        };
        if kind == 4 {
            fs::create_dir(&path).unwrap();
        } else {
            fs::write(&path, bytes).unwrap();
        }
        assert!(!session.cancel_empty_startup().unwrap());
        if kind == 4 {
            assert!(path.is_dir());
        } else {
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
        drop(session);
        assert_eq!(fixture.registry.discover().unwrap().len(), 1);
        fixture.clean();
    }
}

#[test]
fn written_checkpoint_metadata_prevents_claiming_that_startup_never_wrote() {
    let fixture = Fixture::new("checkpoint");
    let session = fixture.registry.begin(&fixture.output).unwrap();
    fs::write(&session.paths().media, b"").unwrap();
    session
        .checkpoint(
            &ct_media::RecordingProgress {
                media_bytes: 0,
                streams: Vec::new(),
            },
            None,
        )
        .unwrap();
    fs::remove_file(&session.paths().media).unwrap();
    let checkpoint = fixture
        .registry
        .root()
        .join(session.id())
        .join("checkpoint.json");
    let before = fs::read(&checkpoint).unwrap();
    assert!(!session.cancel_empty_startup().unwrap());
    assert_eq!(fs::read(&checkpoint).unwrap(), before);
    drop(session);
    assert_eq!(fixture.registry.discover().unwrap().len(), 1);
    fixture.clean();
}

#[test]
fn later_lifecycle_stages_are_never_startup_cancellations() {
    for stage in [Stage::Prepared, Stage::Published, Stage::Acknowledged] {
        let fixture = Fixture::new("stage");
        let session = fixture.registry.begin(&fixture.output).unwrap();
        let state = State {
            stage,
            publication: Some(Publication {
                path: fixture.output.clone(),
                cursor_path: None,
                webcam: None,
                warnings: Vec::new(),
            }),
        };
        storage::append_state(&session.0.dir, &state).unwrap();
        *session.lock().unwrap() = state;
        let journal = session.0.dir.join("journal.jsonl");
        let before = fs::read(&journal).unwrap();
        assert!(!session.cancel_empty_startup().unwrap());
        assert_eq!(fs::read(&journal).unwrap(), before);
        assert_eq!(session.lock().unwrap().stage, stage);
        drop(session);
        fixture.clean();
    }
}

#[cfg(any(windows, unix))]
#[test]
fn an_empty_directory_link_is_not_owned_empty_startup_evidence() {
    let fixture = Fixture::new("link");
    let session = fixture.registry.begin(&fixture.output).unwrap();
    let working = session.paths().media.parent().unwrap().to_owned();
    let saved = fixture.root.join("original-working");
    let target = fixture.root.join("other-empty-directory");
    fs::rename(&working, &saved).unwrap();
    fs::create_dir(&target).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&target, &working).unwrap();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let script = fixture.root.join("junction.ps1");
        fs::write(&script, b"param([string]$Link,[string]$Target)\n$ErrorActionPreference='Stop'\nNew-Item -ItemType Junction -Path $Link -Value $Target | Out-Null\n").unwrap();
        let result = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(&script)
            .arg(&working)
            .arg(&target)
            .creation_flags(0x08000000)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "owned junction fixture: {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    assert!(fs::read_dir(&working).unwrap().next().is_none());
    assert!(!session.cancel_empty_startup().unwrap());
    assert!(target.is_dir() && saved.is_dir());
    #[cfg(windows)]
    fs::remove_dir(&working).unwrap();
    #[cfg(unix)]
    fs::remove_file(&working).unwrap();
    fs::rename(&saved, &working).unwrap();
    drop(session);
    assert_eq!(fixture.registry.discover().unwrap().len(), 1);
    fixture.clean();
}
