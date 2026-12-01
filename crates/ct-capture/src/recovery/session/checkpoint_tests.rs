//! Recovery snapshots that keep failing are retried every 500 ms while the
//! recording continues; no attempt may leave a temporary file behind.

use std::fs;
use std::io;

use super::{CHECKPOINT_TEMPORARY, Session};
use crate::recovery::startup_fixture::Fixture;

fn progress(media_bytes: u64) -> ct_media::RecordingProgress {
    ct_media::RecordingProgress {
        media_bytes,
        streams: Vec::new(),
    }
}

fn temporaries(session: &Session) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(&session.0.dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".tmp"))
        .collect();
    names.sort();
    names
}

#[test]
fn a_refused_snapshot_write_leaves_no_temporary_file_behind() {
    let fixture = Fixture::new("checkpoint-write");
    let session = fixture.registry.begin(&fixture.output).unwrap();
    fs::write(&session.paths().media, b"abc").unwrap();
    session.checkpoint(&progress(0), None).unwrap();
    let checkpoint = session.0.dir.join("checkpoint.json");
    let healthy = fs::read(&checkpoint).unwrap();
    // A filter driver refusing the data after the file was created: every
    // retried attempt fails the same way.
    for attempt in 0..20 {
        let error = session
            .checkpoint_with_sync(&progress(3), None, |_| {
                Err(io::Error::other("write refused"))
            })
            .unwrap_err();
        assert_eq!(error.to_string(), "write refused");
        assert_eq!(
            temporaries(&session),
            Vec::<String>::new(),
            "attempt {attempt} left a temporary file"
        );
    }
    assert_eq!(
        fs::read(&checkpoint).unwrap(),
        healthy,
        "a failed snapshot replaced the previous one"
    );
    session.checkpoint(&progress(3), None).unwrap();
    assert!(temporaries(&session).is_empty());
    assert!(
        String::from_utf8(fs::read(&checkpoint).unwrap())
            .unwrap()
            .contains("\"media_bytes\":3")
    );
    drop(session);
    fixture.clean();
}

#[cfg(windows)]
#[test]
fn a_held_snapshot_temporary_is_reused_instead_of_multiplied() {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 0x1;
    const FILE_SHARE_WRITE: u32 = 0x2;
    let fixture = Fixture::new("checkpoint-held");
    let session = fixture.registry.begin(&fixture.output).unwrap();
    fs::write(&session.paths().media, b"abc").unwrap();
    session.checkpoint(&progress(0), None).unwrap();
    // Like a scanner that opened the new temporary file without delete sharing
    // before the attempt could rename or remove it.
    let temporary = session.0.dir.join(CHECKPOINT_TEMPORARY);
    fs::write(&temporary, b"").unwrap();
    let holder = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(&temporary)
        .unwrap();
    assert!(
        fs::remove_file(&temporary).is_err(),
        "the injected handle must block removing the temporary file"
    );
    for attempt in 0..20 {
        assert!(session.checkpoint(&progress(3), None).is_err());
        assert_eq!(
            temporaries(&session),
            [CHECKPOINT_TEMPORARY],
            "attempt {attempt} added a temporary file"
        );
    }
    drop(holder);
    // Once released, the next attempt replaces the leftover and succeeds.
    session.checkpoint(&progress(3), None).unwrap();
    assert!(temporaries(&session).is_empty());
    assert!(
        String::from_utf8(fs::read(session.0.dir.join("checkpoint.json")).unwrap())
            .unwrap()
            .contains("\"media_bytes\":3")
    );
    drop(session);
    fixture.clean();
}
