//! Portable local-file implementation; native platform acceptance is separate.
use super::{Identity, invalid, same_path};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path};

pub(super) fn identity(file: &File) -> io::Result<Identity> {
    let metadata = file.metadata()?;
    let mut object = [0; 16];
    object[..8].copy_from_slice(&metadata.ino().to_le_bytes());
    Ok(Identity {
        platform: "unix-inode".into(),
        volume: metadata.dev().to_le_bytes(),
        object,
        created: [0; 8],
    })
}

pub(super) fn pin_directory(path: &Path) -> io::Result<Vec<File>> {
    let absolute = std::path::absolute(path)?;
    if !absolute
        .components()
        .all(|part| matches!(part, Component::RootDir | Component::Normal(_)))
    {
        return Err(invalid("render store requires an ordinary local directory"));
    }
    let mut pins = Vec::new();
    for ancestor in absolute.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let metadata = fs::symlink_metadata(ancestor)?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err(invalid("render store directory uses a symbolic link"));
        }
        let file = File::open(ancestor)?;
        same_path(&file, ancestor)?;
        pins.push(file);
    }
    Ok(pins)
}

pub(super) fn open_plain(path: &Path) -> io::Result<File> {
    File::open(path)
}

pub(super) fn create(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .create_new(true)
        .read(true)
        .write(true)
        .open(path)
}

pub(super) fn publish(file: &File, source: &Path, destination: &Path) -> io::Result<()> {
    // A same-volume hard link is an atomic no-replace publication of this file.
    // The private original name is then removed only while it still matches.
    same_path(file, source)?;
    fs::hard_link(source, destination)?;
    same_path(file, destination)?;
    remove_owned(file, source);
    Ok(())
}

pub(super) fn remove_owned(file: &File, path: &Path) {
    if same_path(file, path).is_ok() {
        let _ = fs::remove_file(path);
    }
}
