use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::{Arc, Mutex, OnceLock};

const MAX_FILES: usize = 256;
const MAX_ALIASES: usize = 512;

#[derive(Debug, Clone)]
struct Entry {
    canonical: PathBuf,
    aliases: Vec<PathBuf>,
    file: Arc<Mutex<File>>,
}

#[derive(Default)]
struct Registry {
    entries: Vec<Entry>,
}

fn registry() -> &'static Mutex<Registry> {
    static REGISTRY: OnceLock<Mutex<Registry>> = OnceLock::new();
    REGISTRY.get_or_init(Mutex::default)
}

/// Proof of an approved local input set. The registry retains its own strong pins
/// until process exit, even after this value is dropped. This deliberately keeps
/// those resources read-only across document replacement and automation disable.
#[derive(Debug)]
pub struct LocalInputLease {
    entries: Vec<Entry>,
}

impl LocalInputLease {
    /// Call only after approval and stable local-file/ancestor pinning. Registration
    /// publishes all aliases and capacity changes together, or none on error. No
    /// payload is read here. Only local disk paths and regular non-reparse files
    /// are accepted; network/device paths and alternate streams are rejected.
    pub fn register(paths: &[PathBuf]) -> io::Result<Self> {
        if paths.len() > MAX_FILES {
            return Err(io::Error::other("too many input resources"));
        }
        let mut current = registry()
            .lock()
            .map_err(|_| io::Error::other("input registry poisoned"))?;
        let mut candidate = Registry {
            entries: current.entries.clone(),
        };
        let mut selected = Vec::new();
        for path in paths {
            validate_path(path)?;
            let canonical = path.canonicalize()?;
            validate_path(&canonical)?;
            let index = candidate.entries.iter().position(|entry| {
                entry
                    .aliases
                    .iter()
                    .any(|alias| same_path(alias, &canonical) || same_path(alias, path))
            });
            let index = if let Some(index) = index {
                // A case-sensitive Windows directory can contain distinct names
                // which ordinal comparison equates. Refuse that ambiguity rather
                // than serving an earlier file under a different canonical name.
                if candidate.entries[index].canonical != canonical {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "ambiguous input alias",
                    ));
                }
                index
            } else {
                if candidate.entries.len() == MAX_FILES {
                    return Err(io::Error::other("input resource capacity exhausted"));
                }
                let file = OpenOptions::new()
                    .read(true)
                    .share_mode(1) // FILE_SHARE_READ only: deny writes and deletion.
                    .custom_flags(0x0020_0000) // FILE_FLAG_OPEN_REPARSE_POINT.
                    .open(&canonical)?;
                let metadata = file.metadata()?;
                if !metadata.is_file() || metadata.file_attributes() & 0x400 != 0 {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "input is not a regular local file",
                    ));
                }
                candidate.entries.push(Entry {
                    canonical: canonical.clone(),
                    aliases: Vec::new(),
                    file: Arc::new(Mutex::new(file)),
                });
                candidate.entries.len() - 1
            };
            let entry = &mut candidate.entries[index];
            for alias in [path, &canonical] {
                if !entry
                    .aliases
                    .iter()
                    .any(|previous| same_path(previous, alias))
                {
                    entry.aliases.push(alias.clone());
                }
            }
            selected.push(entry.clone());
        }
        if candidate
            .entries
            .iter()
            .map(|entry| entry.aliases.len())
            .sum::<usize>()
            > MAX_ALIASES
        {
            return Err(io::Error::other("input alias capacity exhausted"));
        }
        *current = candidate;
        Ok(Self { entries: selected })
    }

    /// Probes only a member of this approved set. Normal decoder/probe entrypoints
    /// also consult the process registry, so later consumers retain the restriction.
    pub fn probe(&self, path: &Path) -> crate::Result<ct_model::MediaInfo> {
        let absolute = std::path::absolute(path)?;
        let canonical = path.canonicalize().ok();
        let member = self.entries.iter().any(|entry| {
            entry.aliases.iter().any(|alias| {
                same_path(alias, &absolute)
                    || canonical
                        .as_ref()
                        .is_some_and(|path| same_path(alias, path))
            })
        });
        if !member {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "input is outside this grant",
            )
            .into());
        }
        crate::probe(path)
    }
}

pub(super) fn lookup(path: &Path) -> io::Result<Option<Arc<Mutex<File>>>> {
    // Check remembered spelling BEFORE canonicalization: a vanished/replaced
    // alias must not fall through to the ordinary FFmpeg path.
    let absolute = std::path::absolute(path)?;
    let current = registry()
        .lock()
        .map_err(|_| io::Error::other("input registry poisoned"))?;
    let find = |path: &Path| {
        current
            .entries
            .iter()
            .find(|entry| entry.aliases.iter().any(|alias| same_path(alias, path)))
    };
    if let Some(entry) = find(&absolute) {
        let exact = entry
            .aliases
            .iter()
            .any(|alias| path_units(alias) == path_units(&absolute));
        if exact || path.canonicalize().ok().as_ref() == Some(&entry.canonical) {
            return Ok(Some(Arc::clone(&entry.file)));
        }
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "ambiguous input alias",
        ));
    }
    if let Ok(canonical) = path.canonicalize()
        && let Some(entry) = find(&canonical)
    {
        if entry.canonical != canonical {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "ambiguous input alias",
            ));
        }
        return Ok(Some(Arc::clone(&entry.file)));
    }
    Ok(None)
}

fn validate_path(path: &Path) -> io::Result<()> {
    let mut parts = path.components();
    let disk = matches!(parts.next(), Some(Component::Prefix(prefix))
        if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)));
    let rooted = matches!(parts.next(), Some(Component::RootDir));
    let clean = parts.all(|part| {
        matches!(part, Component::Normal(name)
        if !name.encode_wide().any(|unit| unit == b':' as u16 || unit == 0))
    });
    if !disk || !rooted || !clean {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "input must be an exact local disk path",
        ));
    }
    Ok(())
}

fn path_units(path: &Path) -> Vec<u16> {
    let units: Vec<_> = path
        .as_os_str()
        .encode_wide()
        .map(|unit| {
            if unit == b'/' as u16 {
                b'\\' as u16
            } else {
                unit
            }
        })
        .collect();
    if units.starts_with(&[92, 92, 63, 92]) {
        units[4..].to_vec()
    } else {
        units
    }
}

fn same_path(left: &Path, right: &Path) -> bool {
    // Match ordinary disk and canonical extended-length spellings. Windows's
    // ordinal comparison avoids lossy UTF-8 conversion and ad-hoc Unicode folding.
    let left = path_units(left);
    let right = path_units(right);
    let (Ok(left_len), Ok(right_len)) = (i32::try_from(left.len()), i32::try_from(right.len()))
    else {
        return false;
    };
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CompareStringOrdinal(
            left: *const u16,
            left_len: i32,
            right: *const u16,
            right_len: i32,
            ignore_case: i32,
        ) -> i32;
    }
    // SAFETY: both buffers and explicit lengths stay alive during this pure call.
    unsafe { CompareStringOrdinal(left.as_ptr(), left_len, right.as_ptr(), right_len, 1) == 2 }
}
