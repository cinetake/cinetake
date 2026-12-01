//! A recovery snapshot held open by another process must not end the recording.

use super::*;
use std::os::windows::fs::OpenOptionsExt;
use std::time::{Duration, Instant};

const FILE_SHARE_READ: u32 = 0x1;
const FILE_SHARE_WRITE: u32 = 0x2;

#[test]
fn a_locked_recovery_checkpoint_keeps_the_real_worker_recording() {
    let mut running = Running::new("checkpoint-lock");
    let dir = running.session_dir();
    let checkpoint = dir.join("checkpoint.json");
    // Like a scanner or indexer: open without FILE_SHARE_DELETE, so the snapshot
    // cannot be replaced while this handle lives.
    let holder = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(&checkpoint)
        .expect("hold the healthy checkpoint");
    let probe = dir.join("probe.tmp");
    std::fs::write(&probe, b"{}").unwrap();
    assert!(
        std::fs::rename(&probe, &checkpoint).is_err(),
        "the injected lock must block replacing the checkpoint"
    );
    std::fs::remove_file(&probe).unwrap();
    // The worker checkpoints every 500 ms; several attempts fail meanwhile.
    let blocked = Instant::now() + Duration::from_millis(1_600);
    while Instant::now() < blocked {
        let state = running.snapshot();
        assert!(
            state.terminal.is_none(),
            "a locked recovery snapshot ended the recording: {:?}",
            state.terminal
        );
        assert!(state.cursor_retained && state.lease_held && !state.stopping);
        std::thread::sleep(Duration::from_millis(20));
    }
    drop(holder);
    // Later checkpoints succeed again once the other process lets go.
    std::fs::remove_file(&checkpoint).unwrap();
    let deadline = Instant::now() + fixture::WAIT;
    while !checkpoint.exists() {
        assert!(running.snapshot().terminal.is_none());
        assert!(
            Instant::now() < deadline,
            "no recovery checkpoint was written after the lock was released"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        running.rescue(),
        Ok(0),
        "the stopped worker finished cleanly"
    );
    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".tmp"))
        .collect();
    assert!(
        leftovers.is_empty(),
        "failed snapshots left temporary files: {leftovers:?}"
    );
    running.clean();
}
