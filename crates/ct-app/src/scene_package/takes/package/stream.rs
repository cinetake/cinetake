use super::*;
#[cfg(windows)]
use std::fs::{self, File};
use std::{
    fs::Metadata,
    io::{Read, Seek, SeekFrom, Write},
    sync::atomic::Ordering,
    time::SystemTime,
};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

#[derive(PartialEq, Eq)]
struct Stat {
    bytes: u64,
    modified: SystemTime,
    created: Option<SystemTime>,
}
impl Stat {
    fn new(metadata: &Metadata) -> io::Result<Self> {
        if !metadata.is_file() {
            return Err(invalid("retained take is not a regular file"));
        }
        Ok(Self {
            bytes: metadata.len(),
            modified: metadata.modified()?,
            created: metadata.created().ok(),
        })
    }
}
pub(super) struct Observation {
    stat: Stat,
    identity: same_file::Handle,
}
impl Observation {
    pub(super) fn capture(
        artifact: &mut store::Artifact,
        expected: FileIdentity,
    ) -> io::Result<Self> {
        let file = artifact.file_mut();
        let stat = Stat::new(&file.metadata()?)?;
        if expected.bytes == 0 || expected.bytes > MAX_PAYLOAD || stat.bytes != expected.bytes {
            return Err(invalid("retained take size does not match its receipt"));
        }
        let identity = same_file::Handle::from_file(file.try_clone()?)?;
        let result = Self { stat, identity };
        result.verify(artifact)?;
        Ok(result)
    }
    fn verify(&self, artifact: &mut store::Artifact) -> io::Result<()> {
        let path = artifact.path().to_path_buf();
        let file = artifact.file_mut();
        if Stat::new(&file.metadata()?)? != self.stat
            || same_file::Handle::from_file(file.try_clone()?)? != self.identity
            || same_file::Handle::from_path(&path)? != self.identity
        {
            return Err(invalid("retained take file identity or metadata changed"));
        }
        Ok(())
    }
}

/// The Windows handle rename is the publication point. Every fallible operation
/// is completed before it; cancellation after success is deliberately ignored.
#[cfg(windows)]
pub(super) fn publish(
    destination: &Path,
    prepared: &mut Prepared,
    cancel: &AtomicBool,
) -> io::Result<Receipt> {
    check(cancel)?;
    destination_name(destination)?;
    let _pins = store::pin_destination_parent(destination)?;
    match fs::symlink_metadata(destination) {
        Ok(_) => return Err(io::Error::from(io::ErrorKind::AlreadyExists)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let parent = destination
        .parent()
        .ok_or_else(|| invalid("package parent"))?;
    let mut staging = store::PackageTemp::new(parent)?;
    write_archive(staging.file_mut(), prepared, cancel)?;
    staging.file_mut().sync_all()?;
    let archive_bytes = staging.file_mut().metadata()?.len();
    let archive_sha256 = digest(staging.file_mut(), archive_bytes, cancel)?;
    let receipt = Receipt {
        archive_bytes,
        archive_sha256,
        manifest_sha256: prepared.manifest_sha256(),
    };
    for retained in &mut prepared.artifacts {
        check(cancel)?;
        retained.observation.verify(&mut retained.artifact)?;
    }
    check(cancel)?;
    staging.publish(destination)?;
    // Do not add a fallible check here: the ledger must learn that bytes escaped.
    Ok(receipt)
}

#[cfg(not(windows))]
pub(super) fn publish(_: &Path, _: &mut Prepared, _: &AtomicBool) -> io::Result<Receipt> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "B4 atomic publication is currently Windows-only",
    ))
}

#[cfg(windows)]
fn destination_name(path: &Path) -> io::Result<()> {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| invalid("package destination"))?;
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved_number = stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|n| {
            matches!(
                n,
                "1" | "2"
                    | "3"
                    | "4"
                    | "5"
                    | "6"
                    | "7"
                    | "8"
                    | "9"
                    | "\u{b9}"
                    | "\u{b2}"
                    | "\u{b3}"
            )
        });
    if !path.is_absolute()
        || name.ends_with(['.', ' '])
        || name.chars().any(|c| c < ' ' || "<>:\"/\\|?*".contains(c))
        || matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        || reserved_number
        || path
            .extension()
            .and_then(|s| s.to_str())
            .is_none_or(|s| !s.eq_ignore_ascii_case("scenepkg"))
    {
        return Err(invalid("choose an ordinary local .scenepkg destination"));
    }
    Ok(())
}

pub(super) fn write_archive(
    target: &mut (impl Write + Seek),
    prepared: &mut Prepared,
    cancel: &AtomicBool,
) -> io::Result<()> {
    check(cancel)?;
    if target.stream_position()? != 0 {
        return Err(invalid("nonempty takes archive target"));
    }
    let mut bounded = Bounded {
        inner: target,
        position: 0,
    };
    let mut archive = ZipWriter::new(&mut bounded);
    configure_zip64(&mut archive, prepared)?;
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .unix_permissions(0o644);
    for (retained, summary) in prepared.artifacts.iter_mut().zip(&prepared.summaries) {
        check(cancel)?;
        retained.observation.verify(&mut retained.artifact)?;
        archive
            .start_file(
                &summary.media_path,
                options.large_file(summary.media.bytes >= u64::from(u32::MAX)),
            )
            .map_err(io::Error::other)?;
        let file = retained.artifact.file_mut();
        file.rewind()?;
        let actual = copy(file, &mut archive, summary.media.bytes, cancel)?;
        if actual != summary.media.sha256 {
            return Err(invalid(
                "retained take content differs from reviewed SHA256",
            ));
        }
        retained.observation.verify(&mut retained.artifact)?;
    }
    for license in &prepared.licenses {
        check(cancel)?;
        archive
            .start_file(&license.path, options)
            .map_err(io::Error::other)?;
        // Small writes keep cancellation observable without partial publication.
        for chunk in license.bytes.chunks(64 * 1024) {
            check(cancel)?;
            archive.write_all(chunk)?;
        }
    }
    check(cancel)?;
    archive
        .start_file("manifest.json", options)
        .map_err(io::Error::other)?;
    for chunk in prepared.manifest.chunks(64 * 1024) {
        check(cancel)?;
        archive.write_all(chunk)?;
    }
    archive.finish().map_err(io::Error::other)?;
    check(cancel)
}

fn configure_zip64<W: Write + Seek>(
    writer: &mut ZipWriter<W>,
    prepared: &Prepared,
) -> io::Result<()> {
    let local = |name: &str, bytes: u64| -> u128 {
        30 + name.len() as u128
            + u128::from(bytes)
            + if bytes >= u64::from(u32::MAX) { 20 } else { 0 }
    };
    let end = prepared
        .summaries
        .iter()
        .map(|s| local(&s.media_path, s.media.bytes))
        .sum::<u128>()
        + prepared
            .licenses
            .iter()
            .map(|l| local(&l.path, l.bytes.len() as u64))
            .sum::<u128>()
        + local("manifest.json", prepared.manifest.len() as u64);
    if end > u128::from(manifest::MAX_SAFE) {
        return Err(invalid("takes ZIP64 offset"));
    }
    // The pinned zip writer's default footer uses >; equality also needs ZIP64.
    if end >= u128::from(u32::MAX) {
        writer.set_raw_zip64_extensible_data_sector(Box::new([]));
    }
    Ok(())
}

fn copy(
    source: &mut impl Read,
    target: &mut impl Write,
    bytes: u64,
    cancel: &AtomicBool,
) -> io::Result<[u8; 32]> {
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 1024 * 1024];
    let mut left = bytes;
    while left != 0 {
        check(cancel)?;
        let wanted = left.min(buffer.len() as u64) as usize;
        let n = source.read(&mut buffer[..wanted])?;
        if n == 0 {
            return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
        }
        hash.update(&buffer[..n]);
        target.write_all(&buffer[..n])?;
        left -= n as u64;
    }
    check(cancel)?;
    if source.read(&mut [0])? != 0 {
        return Err(invalid("retained take grew"));
    }
    Ok(hash.finalize().into())
}

#[cfg(windows)]
fn digest(file: &mut File, bytes: u64, cancel: &AtomicBool) -> io::Result<[u8; 32]> {
    file.rewind()?;
    copy(file, &mut io::sink(), bytes, cancel)
}
fn check(cancel: &AtomicBool) -> io::Result<()> {
    if cancel.load(Ordering::Acquire) {
        Err(io::Error::from(io::ErrorKind::Interrupted))
    } else {
        Ok(())
    }
}

struct Bounded<'a, T> {
    inner: &'a mut T,
    position: u64,
}
const ARCHIVE_LIMIT: u64 = MAX_PAYLOAD + 4 * 1024 * 1024;
impl<T: Write + Seek> Write for Bounded<'_, T> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let end = self
            .position
            .checked_add(bytes.len() as u64)
            .filter(|n| *n <= ARCHIVE_LIMIT)
            .ok_or_else(|| invalid("takes archive write limit"))?;
        let n = self.inner.write(bytes)?;
        self.position = end - (bytes.len() - n) as u64;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}
impl<T: Write + Seek> Seek for Bounded<'_, T> {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let next = match from {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.position.checked_add_signed(n),
            SeekFrom::End(n) => self.inner.seek(SeekFrom::End(0))?.checked_add_signed(n),
        }
        .filter(|n| *n <= ARCHIVE_LIMIT)
        .ok_or_else(|| invalid("takes archive seek limit"))?;
        self.position = self.inner.seek(SeekFrom::Start(next))?;
        Ok(self.position)
    }
}
