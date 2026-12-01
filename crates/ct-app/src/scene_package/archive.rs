//! Streaming, no-clobber publication of a retained recording and declared licence.
//! Inputs are open handles. The publisher never reopens source paths or traverses
//! a directory. Cancellation before publication leaves no destination; cancellation
//! after the atomic publication point does not retract an already published file.
use super::manifest::{self, FileIdentity, RecordingSpec};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

mod bounded;
#[cfg(test)]
mod tests;
mod zip64;

/// B1 uses the format's default reader budget rather than creating an unusable
/// multi-terabyte package. Licence text has a separate bounded snapshot budget.
pub(crate) const MAX_UNCOMPRESSED_BYTES: u64 = 20 * 1024 * 1024 * 1024;
pub(crate) const MAX_LICENSE_BYTES: usize = 1024 * 1024;
const BUFFER_BYTES: usize = 1024 * 1024;

#[derive(Debug)]
pub(crate) struct Published {
    pub manifest: Vec<u8>,
    pub video: FileIdentity,
    pub license: Option<FileIdentity>,
    pub archive_bytes: u64,
}

/// `expected` is the identity retained with the reviewed render. It is checked
/// against the actual streamed bytes. Native render/probe evidence for output
/// metadata belongs to the caller; this function does not authenticate claims.
pub(crate) fn publish(
    destination: &Path,
    video: &mut File,
    expected: FileIdentity,
    spec: &RecordingSpec,
    license: Option<&mut File>,
    cancel: &AtomicBool,
) -> io::Result<Published> {
    check_cancel(cancel)?;
    spec.validate()?;
    if destination.file_name().is_none() {
        return Err(manifest::invalid("package destination"));
    }
    if spec.rights.license_attached != license.is_some() {
        return Err(manifest::invalid("declared licence attachment"));
    }
    if !video.metadata()?.is_file() || video.metadata()?.len() != expected.bytes {
        return Err(manifest::invalid("retained recording changed"));
    }
    let license = read_license(license, cancel)?;
    let license_identity = license.as_deref().map(identity);
    let json = spec.to_json(expected, license_identity)?;
    let total = u128::from(expected.bytes)
        + license.as_ref().map_or(0, |l| l.len() as u128)
        + json.len() as u128;
    if total > u128::from(MAX_UNCOMPRESSED_BYTES) {
        return Err(manifest::invalid("package size limit"));
    }
    check_cancel(cancel)?;
    // This early check saves work. persist_noclobber is the race-safe authority.
    match std::fs::symlink_metadata(destination) {
        Ok(_) => return Err(io::Error::from(io::ErrorKind::AlreadyExists)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut staging = tempfile::Builder::new()
        .prefix(".scene-package-")
        .tempfile_in(parent)?;
    video.rewind()?;
    write_archive(
        staging.as_file_mut(),
        video,
        expected,
        &json,
        license.as_deref(),
        cancel,
    )?;
    staging.as_file_mut().sync_all()?;
    let archive_bytes = staging.as_file().metadata()?.len();
    check_cancel(cancel)?;
    staging
        .persist_noclobber(destination)
        .map_err(|e| e.error)?;
    Ok(Published {
        manifest: json,
        video: expected,
        license: license_identity,
        archive_bytes,
    })
}

fn write_archive(
    target: &mut (impl Write + Seek),
    video: &mut impl Read,
    expected: FileIdentity,
    json: &[u8],
    license: Option<&[u8]>,
    cancel: &AtomicBool,
) -> io::Result<()> {
    if target.stream_position()? != 0 {
        return Err(manifest::invalid("nonempty archive target"));
    }
    let mut bounded = bounded::ArchiveWriter::new(target);
    let mut archive = ZipWriter::new(&mut bounded);
    zip64::configure(
        &mut archive,
        expected.bytes,
        json.len() as u64,
        license.map(|v| v.len() as u64),
    )?;
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .unix_permissions(0o644);
    // Known sizes allow seekable headers: ZIP64 iff sizes need its sentinels.
    // The pinned zip crate emits offset-only ZIP64 fields for later small files.
    archive
        .start_file(
            manifest::MEDIA_PATH,
            options.large_file(expected.bytes >= u64::from(u32::MAX)),
        )
        .map_err(io::Error::other)?;
    let actual = copy_video(video, &mut archive, expected.bytes, cancel)?;
    if actual != expected {
        return Err(manifest::invalid("retained recording digest changed"));
    }
    if let Some(license) = license {
        check_cancel(cancel)?;
        archive
            .start_file(manifest::LICENSE_PATH, options)
            .map_err(io::Error::other)?;
        archive.write_all(license)?;
    }
    check_cancel(cancel)?;
    // Stored JSON avoids introducing a compression dependency and cannot violate
    // the profile's expansion-ratio bound. Deflate is a recommendation, not a MUST.
    archive
        .start_file("manifest.json", options)
        .map_err(io::Error::other)?;
    archive.write_all(json)?;
    archive.finish().map_err(io::Error::other)?;
    check_cancel(cancel)
}

fn copy_video(
    source: &mut impl Read,
    target: &mut impl Write,
    bytes: u64,
    cancel: &AtomicBool,
) -> io::Result<FileIdentity> {
    let mut hash = Sha256::new();
    let mut remaining = bytes;
    let mut buffer = vec![0; BUFFER_BYTES];
    while remaining > 0 {
        check_cancel(cancel)?;
        let wanted = remaining.min(buffer.len() as u64) as usize;
        let n = source.read(&mut buffer[..wanted])?;
        if n == 0 {
            return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
        }
        hash.update(&buffer[..n]);
        target.write_all(&buffer[..n])?;
        remaining -= n as u64;
    }
    check_cancel(cancel)?;
    if source.read(&mut [0])? != 0 {
        return Err(manifest::invalid("retained recording grew"));
    }
    Ok(FileIdentity {
        bytes,
        sha256: hash.finalize().into(),
    })
}

fn read_license(file: Option<&mut File>, cancel: &AtomicBool) -> io::Result<Option<Vec<u8>>> {
    let Some(file) = file else {
        return Ok(None);
    };
    check_cancel(cancel)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > MAX_LICENSE_BYTES as u64 {
        return Err(manifest::invalid("licence file limit"));
    }
    file.rewind()?;
    let mut bytes = Vec::new();
    Read::by_ref(file)
        .take(MAX_LICENSE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    check_cancel(cancel)?;
    if bytes.len() > MAX_LICENSE_BYTES
        || bytes.len() as u64 != metadata.len()
        || std::str::from_utf8(&bytes).is_err()
    {
        return Err(manifest::invalid("licence must be retained UTF-8 text"));
    }
    Ok(Some(bytes))
}

fn identity(bytes: &[u8]) -> FileIdentity {
    FileIdentity {
        bytes: bytes.len() as u64,
        sha256: Sha256::digest(bytes).into(),
    }
}
fn check_cancel(cancel: &AtomicBool) -> io::Result<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(io::Error::from(io::ErrorKind::Interrupted))
    } else {
        Ok(())
    }
}
