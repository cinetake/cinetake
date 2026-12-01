//! Reusable assets with independent media copies in the platform data directory.

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use ct_model::Project;
use serde::{Deserialize, Serialize};

pub mod selection;

#[cfg(test)]
pub(crate) mod transcript_tests;

const VERSION: u32 = 2;
const MANIFEST: &str = "manifest.json";
const MAX_JSON_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AssetKind {
    Composition,
    Effects,
    Template,
}

#[derive(Debug, Clone)]
pub struct AssetEntry {
    pub id: String,
    pub name: String,
    pub kind: AssetKind,
    pub duration: ct_model::Time,
}

#[derive(Debug, Default)]
pub struct LibraryScan {
    pub entries: Vec<AssetEntry>,
    pub invalid: usize,
}

#[derive(Debug)]
pub enum LibraryError {
    Io(std::io::Error),
    InvalidName,
    DuplicateName,
    InvalidAsset,
    NewerVersion,
    MissingFile(PathBuf),
    InvalidSelection,
    Cancelled,
}

impl From<std::io::Error> for LibraryError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

pub type Result<T> = std::result::Result<T, LibraryError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Manifest {
    version: u32,
    name: String,
    kind: AssetKind,
    #[serde(default)]
    duration: ct_model::Time,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    archived: bool,
}

#[derive(Debug, Clone)]
pub struct AssetLibrary {
    root: PathBuf,
}

fn project_file() -> String {
    format!("project.{}", ct_brand::PROJECT_EXT)
}

fn read_json(path: &Path) -> Result<String> {
    let file = fs::File::open(path)?;
    if file.metadata()?.len() > MAX_JSON_BYTES {
        return Err(LibraryError::InvalidAsset);
    }
    let mut text = String::new();
    file.take(MAX_JSON_BYTES + 1).read_to_string(&mut text)?;
    if text.len() as u64 > MAX_JSON_BYTES {
        return Err(LibraryError::InvalidAsset);
    }
    Ok(text)
}

impl AssetLibrary {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn default_path() -> Option<PathBuf> {
        crate::settings::app_dirs().map(|dirs| dirs.data_local_dir().join("library"))
    }

    fn directory(&self, id: &str) -> Result<PathBuf> {
        if !id.starts_with("asset-")
            || id.len() > 100
            || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(LibraryError::InvalidAsset);
        }
        let path = self.root.join(id);
        if path.exists() && !path.canonicalize()?.starts_with(self.root.canonicalize()?) {
            return Err(LibraryError::InvalidAsset);
        }
        Ok(path)
    }

    fn manifest(&self, id: &str) -> Result<Manifest> {
        let text = read_json(&self.directory(id)?.join(MANIFEST))?;
        let manifest: Manifest =
            serde_json::from_str(&text).map_err(|_| LibraryError::InvalidAsset)?;
        if manifest.version > VERSION {
            return Err(LibraryError::NewerVersion);
        }
        if manifest.version == 0 || !valid_name(&manifest.name) {
            return Err(LibraryError::InvalidAsset);
        }
        Ok(manifest)
    }

    pub fn scan(&self) -> Result<LibraryScan> {
        let mut scan = LibraryScan::default();
        let folders = match fs::read_dir(&self.root) {
            Ok(folders) => folders,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(scan),
            Err(error) => return Err(error.into()),
        };
        for folder in folders {
            let folder = folder?;
            let id = folder.file_name().to_string_lossy().into_owned();
            if !id.starts_with("asset-") || !folder.file_type()?.is_dir() {
                continue;
            }
            match self.manifest(&id) {
                Ok(manifest) if !manifest.archived => scan.entries.push(AssetEntry {
                    id,
                    name: manifest.name,
                    kind: manifest.kind,
                    duration: manifest.duration,
                }),
                Ok(_) => {}
                Err(_) => scan.invalid += 1,
            }
        }
        scan.entries.sort_by_key(|entry| entry.name.to_lowercase());
        Ok(scan)
    }

    fn check_name(&self, name: &str, except: Option<&str>) -> Result<()> {
        if !valid_name(name) {
            return Err(LibraryError::InvalidName);
        }
        if self.scan()?.entries.iter().any(|entry| {
            Some(entry.id.as_str()) != except
                && entry.name.to_lowercase() == name.trim().to_lowercase()
        }) {
            return Err(LibraryError::DuplicateName);
        }
        Ok(())
    }

    pub fn save(&self, name: &str, kind: AssetKind, project: &Project) -> Result<AssetEntry> {
        self.save_cancellable(name, kind, project, &AtomicBool::new(false))
    }

    /// Publishes the manifest only after every dependency has been copied. A failed
    /// or cancelled save removes only the newly created staging directory.
    pub fn save_cancellable(
        &self,
        name: &str,
        kind: AssetKind,
        project: &Project,
        cancel: &AtomicBool,
    ) -> Result<AssetEntry> {
        self.check_name(name, None)?;
        validate_asset(project, kind)?;
        fs::create_dir_all(&self.root)?;
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let id = format!(
            "asset-{stamp:x}-{:x}-{:x}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let staging = self.root.join(format!(".pending-{id}"));
        fs::create_dir(&staging)?;
        let result = (|| {
            let mut copy = project.clone();
            // Enforce the boundary for public callers that bypass selection capture.
            copy.transcripts = Default::default();
            let mut paths = Vec::new();
            copy.for_each_path_mut(|path| {
                if !path.as_os_str().is_empty() {
                    paths.push(path.clone())
                }
            });
            let mut replacements = HashMap::new();
            let mut copied: HashMap<PathBuf, PathBuf> = HashMap::new();
            fs::create_dir(staging.join("assets"))?;
            for source in paths {
                if cancel.load(Ordering::Acquire) {
                    return Err(LibraryError::Cancelled);
                }
                let canonical = source
                    .canonicalize()
                    .map_err(|_| LibraryError::MissingFile(source.clone()))?;
                if !canonical.is_file() {
                    return Err(LibraryError::MissingFile(source));
                }
                let destination = if let Some(relative) = copied.get(&canonical) {
                    relative.clone()
                } else {
                    let extension = source
                        .extension()
                        .and_then(|e| e.to_str())
                        .filter(|e| {
                            !e.is_empty()
                                && e.len() <= 16
                                && e.bytes().all(|b| b.is_ascii_alphanumeric())
                        })
                        .unwrap_or("bin");
                    // Forward slashes are part of the portable asset format.
                    let relative =
                        PathBuf::from(format!("assets/file-{:04}.{extension}", copied.len()));
                    copy_file(&canonical, &staging.join(&relative), cancel)?;
                    copied.insert(canonical, relative.clone());
                    relative
                };
                replacements.insert(source, destination);
            }
            copy.for_each_path_mut(|path| {
                if let Some(relative) = replacements.get(path) {
                    *path = relative.clone();
                }
            });
            fs::write(
                staging.join(project_file()),
                copy.to_json(None).map_err(|_| LibraryError::InvalidAsset)?,
            )?;
            write_manifest(
                &staging,
                &Manifest {
                    version: if kind == AssetKind::Template { 2 } else { 1 },
                    name: name.trim().into(),
                    kind,
                    duration: project.timeline.end(),
                    archived: false,
                },
            )?;
            if cancel.load(Ordering::Acquire) {
                return Err(LibraryError::Cancelled);
            }
            self.check_name(name, None)?;
            fs::rename(&staging, self.directory(&id)?)?;
            Ok(AssetEntry {
                id,
                name: name.trim().into(),
                kind,
                duration: project.timeline.end(),
            })
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(&staging);
        }
        result
    }

    pub fn load(&self, id: &str) -> Result<Project> {
        let manifest = self.manifest(id)?;
        let directory = self.directory(id)?;
        let canonical_directory = directory.canonicalize()?;
        let root = self.root.canonicalize()?;
        if !canonical_directory.starts_with(&root) {
            return Err(LibraryError::InvalidAsset);
        }
        let text = read_json(&directory.join(project_file()))?;
        let mut project = Project::from_json(&text, None).map_err(|error| match error {
            ct_model::ProjectError::TooNew(_) => LibraryError::NewerVersion,
            _ => LibraryError::InvalidAsset,
        })?;
        validate_asset(&project, manifest.kind)?;
        let mut error = None;
        project.for_each_path_mut(|path| {
            if error.is_some() || path.as_os_str().is_empty() {
                return;
            }
            if !safe_relative(path) {
                error = Some(LibraryError::InvalidAsset);
                return;
            }
            let joined = directory.join(&*path);
            match joined.canonicalize() {
                Ok(resolved)
                    if resolved.starts_with(&canonical_directory) && resolved.is_file() =>
                {
                    *path = joined
                }
                Ok(_) => error = Some(LibraryError::InvalidAsset),
                Err(_) => error = Some(LibraryError::MissingFile(joined)),
            }
        });
        if let Some(error) = error {
            return Err(error);
        }
        Ok(project)
    }

    pub fn rename(&self, id: &str, name: &str) -> Result<()> {
        self.check_name(name, Some(id))?;
        let mut manifest = self.manifest(id)?;
        manifest.name = name.trim().into();
        write_manifest(&self.directory(id)?, &manifest)
    }

    /// Removes an entry from the drawer, retaining files that open/saved projects
    /// may reference. Reclaiming dependency storage is a separate explicit operation.
    pub fn archive(&self, id: &str) -> Result<()> {
        let mut manifest = self.manifest(id)?;
        manifest.archived = true;
        write_manifest(&self.directory(id)?, &manifest)
    }
}

fn validate_asset(project: &Project, kind: AssetKind) -> Result<()> {
    if let Some(theme) = &project.theme {
        theme.validate().map_err(|_| LibraryError::InvalidAsset)?;
    }
    project
        .timeline
        .validate()
        .map_err(|_| LibraryError::InvalidAsset)?;
    project
        .validate_media_references()
        .map_err(|_| LibraryError::InvalidAsset)?;
    if kind != AssetKind::Template && project.timeline.end() <= ct_model::Time::ZERO {
        return Err(LibraryError::InvalidAsset);
    }
    if kind == AssetKind::Effects {
        let clips = project.timeline.clips_recursive();
        let [clip] = clips.as_slice() else {
            return Err(LibraryError::InvalidAsset);
        };
        if clip.source != ct_model::ClipSource::Color([255; 4])
            || clip.start != ct_model::Time::ZERO
            || clip
                .effects
                .matte
                .is_some_and(|matte| matches!(matte.source, ct_model::matte::MatteSource::Track(_)))
        {
            return Err(LibraryError::InvalidAsset);
        }
    }
    Ok(())
}

fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= 120 && !name.chars().any(char::is_control)
}

fn safe_relative(path: &Path) -> bool {
    !path.is_absolute()
        && !path.as_os_str().to_string_lossy().contains(['\\', ':'])
        && path
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

fn write_manifest(directory: &Path, manifest: &Manifest) -> Result<()> {
    let json = serde_json::to_string_pretty(manifest).map_err(|_| LibraryError::InvalidAsset)?;
    let temp = directory.join("manifest.tmp");
    fs::write(&temp, json)?;
    fs::rename(temp, directory.join(MANIFEST))?;
    Ok(())
}

fn copy_file(source: &Path, destination: &Path, cancel: &AtomicBool) -> Result<()> {
    let mut input = fs::File::open(source)?;
    let mut output = fs::File::create(destination)?;
    let mut buffer = vec![0; 1024 * 1024];
    loop {
        if cancel.load(Ordering::Acquire) {
            return Err(LibraryError::Cancelled);
        }
        let count = input.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        output.write_all(&buffer[..count])?;
    }
    output.sync_all()?;
    Ok(())
}
