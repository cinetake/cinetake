use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use super::{Descriptor, State};
use serde::{Serialize, de::DeserializeOwned};

pub(super) const DESCRIPTOR: &str = "session.json";
pub(super) const JOURNAL: &str = "journal.jsonl";
const MAX_DESCRIPTOR: u64 = 64 * 1024;
const MAX_JOURNAL: u64 = 1024 * 1024;
static SERIAL: AtomicU64 = AtomicU64::new(0);

pub(super) fn identifier() -> String {
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!(
        "{:x}-{time:x}-{:x}",
        std::process::id(),
        SERIAL.fetch_add(1, Ordering::Relaxed)
    )
}

pub(super) fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 96 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

pub(super) fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

pub(super) fn lock(file: &File) -> io::Result<()> {
    file.try_lock().map_err(|error| match error {
        TryLockError::WouldBlock => {
            io::Error::new(io::ErrorKind::WouldBlock, "recording is active")
        }
        TryLockError::Error(error) => error,
    })
}

pub(super) fn read_json<T: DeserializeOwned>(path: &Path) -> io::Result<T> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_DESCRIPTOR + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_DESCRIPTOR {
        return Err(invalid("descriptor is too large"));
    }
    serde_json::from_slice(&bytes).map_err(io::Error::other)
}

pub(super) fn write_new_with_sync(
    path: &Path,
    value: &impl Serialize,
    sync: impl FnOnce(&File) -> io::Result<()>,
) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    write_json_line(&mut file, value)?;
    sync(&file)
}

fn write_json_line(file: &mut File, value: &impl Serialize) -> io::Result<()> {
    serde_json::to_writer(&mut *file, value).map_err(io::Error::other)?;
    file.write_all(b"\n")
}

pub(super) fn publish_descriptor(dir: &Path, descriptor: &Descriptor) -> io::Result<()> {
    // Retain a failed stage alongside the journal as initialization evidence.
    let mut temporary = tempfile::Builder::new()
        .prefix("session-")
        .suffix(".json.tmp")
        .disable_cleanup(true)
        .tempfile_in(dir)?;
    write_json_line(temporary.as_file_mut(), descriptor)?;
    temporary.as_file().sync_all()?;
    // On Windows this is a same-directory move without replacing the destination.
    temporary
        .persist_noclobber(dir.join(DESCRIPTOR))
        .map(drop)
        .map_err(|failure| {
            let _ = failure.file.keep();
            failure.error
        })
}

pub(super) fn read_descriptor(dir: &Path) -> io::Result<Descriptor> {
    let descriptor: Descriptor = read_json(&dir.join(DESCRIPTOR))?;
    if descriptor.version != 1
        || !valid_id(&descriptor.id)
        || dir
            .file_name()
            .is_none_or(|name| name != descriptor.id.as_str())
        || !descriptor.output.is_absolute()
        || descriptor.output.file_name().is_none()
    {
        return Err(invalid("invalid recording descriptor"));
    }
    Ok(descriptor)
}

pub(super) fn read_state(dir: &Path) -> io::Result<State> {
    let mut bytes = Vec::new();
    File::open(dir.join(JOURNAL))?
        .take(MAX_JOURNAL + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_JOURNAL {
        return Err(invalid("recording journal is too large"));
    }
    let mut last = None;
    for line in bytes.split_inclusive(|byte| *byte == b'\n') {
        if line.last() != Some(&b'\n') {
            break;
        }
        let Ok(state) = serde_json::from_slice::<State>(line) else {
            break;
        };
        last = Some(state);
    }
    last.ok_or_else(|| invalid("recording journal has no complete state"))
}

pub(super) fn append_state(dir: &Path, state: &State) -> io::Result<()> {
    let path = dir.join(JOURNAL);
    if std::fs::metadata(&path).is_ok_and(|meta| meta.len() > MAX_JOURNAL - MAX_DESCRIPTOR) {
        return Err(invalid("recording journal is full"));
    }
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    let mut bytes = Vec::new();
    Read::by_ref(&mut file)
        .take(MAX_JOURNAL + 1)
        .read_to_end(&mut bytes)?;
    let mut valid = 0;
    for line in bytes.split_inclusive(|byte| *byte == b'\n') {
        if line.last() != Some(&b'\n') || serde_json::from_slice::<State>(line).is_err() {
            break;
        }
        valid += line.len();
    }
    if valid < bytes.len() {
        let backup = dir.join(format!("journal-tail-{}.jsonl", identifier()));
        let mut backup = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(backup)?;
        backup.write_all(&bytes[valid..])?;
        backup.sync_all()?;
        // Only damaged registry metadata is repaired. The original tail remains
        // beside it, and media/input-log originals are never truncated.
        file.set_len(valid as u64)?;
    }
    file.seek(SeekFrom::End(0))?;
    write_json_line(&mut file, state)?;
    file.sync_all()
}

pub(super) fn working(descriptor: &Descriptor) -> PathBuf {
    descriptor
        .output
        .parent()
        .expect("absolute file path")
        .join(format!(".ct-recording-{}", descriptor.id))
}

pub(super) fn cancelled(cancel: &AtomicBool) -> io::Result<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "recovery cancelled",
        ))
    } else {
        Ok(())
    }
}

/// Fast on ordinary local filesystems. The fallback still creates, never replaces.
/// A partially copied destination is retained if the process dies; the journal never
/// advertises it as published, and a recovery attempt selects a fresh destination.
pub(super) fn publish(source: &Path, destination: &Path, cancel: &AtomicBool) -> io::Result<()> {
    cancelled(cancel)?;
    match std::fs::hard_link(source, destination) {
        Ok(()) => return OpenOptions::new().write(true).open(destination)?.sync_all(),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => return Err(error),
        Err(_) => {}
    }
    let mut input = File::open(source)?;
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)?;
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        cancelled(cancel)?;
        let count = input.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        output.write_all(&buffer[..count])?;
    }
    output.sync_all()
}
