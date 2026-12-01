//! Fresh owned staging only. No recursive cleanup and no replacement publication.
use super::*;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::{fs::MetadataExt, fs::OpenOptionsExt};
use std::path::{Component, Path, Prefix};
use std::time::Instant;
use windows_sys::Win32::Storage::FileSystem::*;

mod stage;
use stage::Stage;

fn refused(message: &'static str) -> Failure {
    Failure::Other(message.into())
}

fn check(cancel: &AtomicBool, begun: Instant) -> Result<(), Failure> {
    if cancel.load(Ordering::Acquire) {
        return Err(Failure::Cancelled);
    }
    if begun.elapsed() > Duration::from_secs(30 * 60) {
        return Err(refused("cap-model-download-timeout"));
    }
    Ok(())
}

/// Pin the selected local directory and its ancestors against replacement while
/// the worker creates and publishes its own children. No network paths/reparse nodes.
fn pin_parent(path: &Path) -> Result<Vec<File>, Failure> {
    let mut components = path.components();
    let drive = match components.next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) => drive,
            _ => return Err(refused("cap-model-download-folder-error")),
        },
        _ => return Err(refused("cap-model-download-folder-error")),
    };
    if !matches!(components.next(), Some(Component::RootDir))
        || !components.all(|part| matches!(part, Component::Normal(_)))
    {
        return Err(refused("cap-model-download-folder-error"));
    }
    let root = [u16::from(drive), b':' as u16, b'\\' as u16, 0];
    // SAFETY: the drive root is a fixed NUL-terminated UTF-16 array.
    if !matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3 | 6) {
        return Err(refused("cap-model-download-folder-error"));
    }
    let mut pins = Vec::new();
    for ancestor in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let file = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(ancestor)?;
        let metadata = file.metadata()?;
        let forbidden = FILE_ATTRIBUTE_REPARSE_POINT
            | FILE_ATTRIBUTE_OFFLINE
            | FILE_ATTRIBUTE_RECALL_ON_OPEN
            | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
            | FILE_ATTRIBUTE_DEVICE;
        if !metadata.is_dir() || metadata.file_attributes() & forbidden != 0 {
            return Err(refused("cap-model-download-folder-error"));
        }
        pins.push(file);
    }
    Ok(pins)
}

pub(super) fn download(
    parent: &Path,
    plan: &Plan,
    cancel: &AtomicBool,
    progress: &AtomicU64,
    repaint: &Repaint,
) -> Result<Pair, Failure> {
    let begun = Instant::now();
    check(cancel, begun)?;
    let _parent = pin_parent(parent)?;
    let parent = parent.canonicalize()?;
    let destination = parent.join(DIRECTORY);
    match fs::symlink_metadata(&destination) {
        Ok(_) => return Err(refused("cap-model-download-collision")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let mut stage = Stage::new(&parent)?;
    let mut buffer = [0u8; 64 * 1024];
    for pin in &plan.pins {
        check(cancel, begun)?;
        let mut response = super::http::open(&pin.url, plan, cancel)?;
        let output = stage.create(pin.name)?;
        let mut hash = Sha256::new();
        let mut received = 0u64;
        loop {
            check(cancel, begun)?;
            // One extra byte detects oversize bodies without consuming the rest.
            let cap = (pin.bytes - received + 1).min(buffer.len() as u64) as usize;
            let count = response.read(&mut buffer[..cap])?;
            check(cancel, begun)?;
            if count == 0 {
                break;
            }
            received += count as u64;
            if received > pin.bytes {
                return Err(refused("cap-model-download-integrity-error"));
            }
            output.write_all(&buffer[..count])?;
            hash.update(&buffer[..count]);
            progress.fetch_add(count as u64, Ordering::Relaxed);
            repaint();
        }
        if received != pin.bytes || format!("{:x}", hash.finalize()) != pin.sha {
            return Err(refused("cap-model-download-integrity-error"));
        }
        output.sync_all()?;
    }
    check(cancel, begun)?;
    stage.publish(&destination, &plan.pins)?;
    // Do not undo completed publication when cancellation arrives after rename.
    Ok(Pair {
        model: destination.join(plan.pins[0].name),
        vad: destination.join(plan.pins[1].name),
    })
}
