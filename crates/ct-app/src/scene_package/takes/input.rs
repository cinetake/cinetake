//! Retained, read-only take project input. This never adopts a document, opens
//! project media, changes history or interprets a Scene Package payload.
use crate::scene_package::store;
use ct_model::Project;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, Metadata},
    io::{self, Read, Seek},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::SystemTime,
};

mod finite;
pub(super) fn require_finite(project: &ct_model::Project) -> std::io::Result<()> {
    finite::check(project, &std::sync::atomic::AtomicBool::new(false))
}
#[cfg(test)]
mod tests;

const MAX_BYTES: u64 = 64 * 1024 * 1024;

pub(crate) struct RetainedProject {
    project: Project,
    custody: Mutex<Custody>,
}

impl RetainedProject {
    #[cfg(windows)]
    pub(crate) fn open(path: &Path, cancel: &AtomicBool) -> io::Result<Self> {
        check(cancel)?;
        check_path(path)?;
        // Reuse the B1 local-directory implementation. Pins deny ancestor
        // deletion; the retained plain file denies write/delete sharing.
        let ancestors = store::pin_destination_parent(path)?;
        let file = store::open_retained_input(path)?;
        let observation = Observation::new(&file.metadata()?)?;
        let identity = same_file::Handle::from_file(file.try_clone()?)?;
        let canonical = fs::canonicalize(path)?;
        check_path(&canonical)?;
        let mut custody = Custody {
            file,
            observation,
            identity,
            path: path.into(),
            canonical,
            sha256: [0; 32],
            _ancestors: ancestors,
        };
        custody.current()?;
        let mut original = Vec::with_capacity(custody.observation.bytes as usize);
        custody.sha256 = custody.read(cancel, |bytes| original.extend_from_slice(bytes))?;
        custody.current()?;
        let json = std::str::from_utf8(&original).map_err(io::Error::other)?;
        check(cancel)?;
        let project = Project::from_json(json, path.parent()).map_err(io::Error::other)?;
        check(cancel)?;
        // JSON f64 may be finite yet overflow a model f32. JSON serializers
        // otherwise turn that infinity into null; reject the actual model value.
        finite::check(&project, cancel)?;
        custody.current()?;
        check(cancel)?;
        Ok(Self {
            project,
            custody: Mutex::new(custody),
        })
    }

    #[cfg(not(windows))]
    pub(crate) fn open(_: &Path, _: &AtomicBool) -> io::Result<Self> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Retained take project input is currently Windows-only",
        ))
    }

    pub(crate) fn project(&self) -> &Project {
        &self.project
    }

    /// Rehash only the original retained JSON, not any project resource. The B1
    /// Capture separately owns fonts, media and render-environment freshness.
    pub(crate) fn verify(&self, cancel: &AtomicBool) -> io::Result<()> {
        check(cancel)?;
        let mut custody = self
            .custody
            .lock()
            .map_err(|_| io::Error::other("take input custody lock poisoned"))?;
        custody.current()?;
        let hash = custody.read(cancel, |_| {})?;
        if hash != custody.sha256 {
            return Err(changed());
        }
        custody.current()?;
        check(cancel)
    }
}

#[derive(PartialEq, Eq)]
struct Observation {
    bytes: u64,
    modified: SystemTime,
    created: Option<SystemTime>,
}
impl Observation {
    fn new(metadata: &Metadata) -> io::Result<Self> {
        if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_BYTES {
            return Err(invalid(
                "take project must be a regular file containing 1..67108864 bytes",
            ));
        }
        Ok(Self {
            bytes: metadata.len(),
            modified: metadata.modified()?,
            created: metadata.created().ok(),
        })
    }
}

struct Custody {
    file: File,
    observation: Observation,
    identity: same_file::Handle,
    path: PathBuf,
    canonical: PathBuf,
    sha256: [u8; 32],
    _ancestors: Vec<File>,
}
impl Custody {
    fn current(&self) -> io::Result<()> {
        if Observation::new(&self.file.metadata()?)? != self.observation
            || same_file::Handle::from_file(self.file.try_clone()?)? != self.identity
        {
            return Err(changed());
        }
        for path in [&self.path, &self.canonical] {
            let file = store::open_retained_input(path)?;
            if Observation::new(&file.metadata()?)? != self.observation
                || same_file::Handle::from_file(file)? != self.identity
            {
                return Err(changed());
            }
        }
        Ok(())
    }

    fn read(&mut self, cancel: &AtomicBool, mut accept: impl FnMut(&[u8])) -> io::Result<[u8; 32]> {
        self.file.rewind()?;
        let mut digest = Sha256::new();
        let mut buffer = [0; 64 * 1024];
        let mut count = 0u64;
        loop {
            check(cancel)?;
            let n = self.file.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            count = count
                .checked_add(n as u64)
                .filter(|n| *n <= self.observation.bytes)
                .ok_or_else(changed)?;
            digest.update(&buffer[..n]);
            accept(&buffer[..n]);
        }
        if count != self.observation.bytes {
            return Err(changed());
        }
        check(cancel)?;
        Ok(digest.finalize().into())
    }
}

#[cfg(windows)]
fn check_path(path: &Path) -> io::Result<()> {
    use std::{
        os::windows::ffi::OsStrExt,
        path::{Component, Prefix},
    };
    if !path.is_absolute()
        || path.to_str().is_none()
        || path.as_os_str().encode_wide().count() > 32760
    {
        return Err(invalid(
            "take input requires an absolute local Unicode path",
        ));
    }
    let mut parts = path.components();
    if !matches!(parts.next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(d)|Prefix::VerbatimDisk(d) if d.is_ascii_alphabetic()))
        || !matches!(parts.next(), Some(Component::RootDir))
    {
        return Err(invalid("network/device take input paths are unsupported"));
    }
    for (index, part) in parts.enumerate() {
        let Component::Normal(name) = part else {
            return Err(invalid("take input traversal path"));
        };
        let name = name
            .to_str()
            .ok_or_else(|| invalid("non-Unicode take input path"))?;
        if index >= 128
            || name.ends_with(['.', ' '])
            || name.chars().any(|c| c < ' ' || "<>:\"/\\|?*".contains(c))
        {
            return Err(invalid("unsupported take input path component"));
        }
        let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
        let numbered = stem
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
        if numbered
            || matches!(
                stem.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            )
        {
            return Err(invalid("take input device path"));
        }
    }
    if path
        .extension()
        .and_then(|s| s.to_str())
        .is_none_or(|s| !s.eq_ignore_ascii_case(ct_brand::PROJECT_EXT))
    {
        return Err(invalid("take input must be a project file"));
    }
    Ok(())
}

fn check(cancel: &AtomicBool) -> io::Result<()> {
    if cancel.load(Ordering::Acquire) {
        Err(io::Error::from(io::ErrorKind::Interrupted))
    } else {
        Ok(())
    }
}
fn changed() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "retained take project changed")
}
fn invalid(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, reason)
}
