//! Explicit metadata-first input grants. No probe, decoder, sidecar search or UI.
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, Metadata};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use ct_media::restricted_input::LocalInputLease;
use ct_model::{Project, cursor_edit::CursorReplacement};

#[path = "input_grants/approved_effect.rs"]
pub(super) mod approved_effect;

#[path = "input_grants/approved_lut.rs"]
pub(super) mod approved_lut;

pub const MAX_PROJECT_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_RESOURCES: usize = 128;
pub const MAX_IMPORT_FILES: usize = 32;

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

/// The ordinary drive or UNC spelling of a canonical path, for storage only.
///
/// `fs::canonicalize` answers with the extended-length `\\?\` spelling on
/// Windows. `Path` equality and project-relative paths treat that as another
/// root than the ordinary spelling used by file dialogs, the media bin and the
/// project loader, so adopted document and resource paths must not keep it.
/// Pins and identity checks keep the canonical spelling. The verbatim spelling
/// is kept whenever ordinary Win32 parsing could reinterpret a component, and
/// for long paths (see `ORDINARY_PATH_LIMIT`), where only it still works.
pub(in crate::automation) fn ordinary_spelling(path: &Path) -> PathBuf {
    match reversible_ordinary(path) {
        Some(ordinary) if within_ordinary_limit(&ordinary) => ordinary,
        _ => path.to_owned(),
    }
}

/// Whether two stored paths name the same location, ignoring only a reversible
/// extended-length prefix. For duplicate checks, never for pins or identity.
pub(in crate::automation) fn same_spelling(left: &Path, right: &Path) -> bool {
    let comparable = |path: &Path| reversible_ordinary(path).unwrap_or_else(|| path.to_owned());
    comparable(left) == comparable(right)
}

/// Ordinary spellings must stay strictly below this many UTF-16 units.
///
/// The app declares no long-path awareness, so raw Win32 calls fail on ordinary
/// paths of `MAX_PATH` (260) units or more. Saves publish through such a call
/// (tempfile's `MoveFileExW`), from a `.tmp` sibling with six random characters
/// that is up to nine units longer than the saved path. This is the limit at
/// which std itself switches to the verbatim form (the `CreateDirectoryW`
/// limit), so a saved path and its staging sibling both stay below `MAX_PATH`.
#[cfg(windows)]
const ORDINARY_PATH_LIMIT: usize = 248;

#[cfg(windows)]
fn within_ordinary_limit(path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().count() < ORDINARY_PATH_LIMIT
}

#[cfg(not(windows))]
fn within_ordinary_limit(_path: &Path) -> bool {
    true
}

/// The exact ordinary spelling of a verbatim drive or UNC path when ordinary
/// Win32 parsing names the same location; `None` for every other path.
fn reversible_ordinary(path: &Path) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        let text = path.to_str()?;
        let mut components = path.components();
        let ordinary = match components.next()? {
            Component::Prefix(prefix) => match prefix.kind() {
                Prefix::VerbatimDisk(_) => text.strip_prefix(r"\\?\").map(str::to_owned),
                Prefix::VerbatimUNC(server, share)
                    if [server, share]
                        .iter()
                        .all(|name| name.to_str().is_some_and(ordinary_name)) =>
                {
                    text.strip_prefix(r"\\?\UNC\")
                        .map(|rest| format!(r"\\{rest}"))
                }
                _ => None,
            },
            _ => None,
        }?;
        (matches!(components.next(), Some(Component::RootDir))
            && components.all(|component| {
                matches!(component, Component::Normal(name)
                    if name.to_str().is_some_and(ordinary_name))
            }))
        .then(|| PathBuf::from(ordinary))
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}

/// True when Win32 parses `name` as exactly this one ordinary path component.
#[cfg(windows)]
fn ordinary_name(name: &str) -> bool {
    if name.is_empty()
        || name.ends_with(['.', ' '])
        || name
            .chars()
            .any(|character| character < ' ' || "<>:\"/\\|?*".contains(character))
    {
        return false;
    }
    // Device names are reserved in every directory and with any extension.
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    let numbered_device = stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|number| {
            let mut digits = number.chars();
            matches!(digits.next(), Some('0'..='9' | '¹' | '²' | '³')) && digits.next().is_none()
        });
    !numbered_device
        && !matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
}

#[derive(Clone, PartialEq, Eq)]
struct Observation {
    bytes: u64,
    modified: SystemTime,
    created: SystemTime,
}

impl Observation {
    fn of(metadata: &Metadata) -> io::Result<Self> {
        Ok(Self {
            bytes: metadata.len(),
            modified: metadata.modified()?,
            created: metadata.created()?,
        })
    }
}

struct PinnedFile {
    /// Original resolved absolute spelling used by the project, never rewritten.
    supplied: PathBuf,
    canonical: PathBuf,
    file: File,
    identity: same_file::Handle,
    observed: Observation,
    _ancestors: Vec<File>,
}

impl PinnedFile {
    fn open(path: &Path) -> io::Result<Self> {
        #[cfg(windows)]
        {
            windows::pin(path)
        }
        #[cfg(not(windows))]
        {
            let _ = path;
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "input grants currently require Windows file pinning",
            ))
        }
    }

    fn validate(&self) -> io::Result<()> {
        #[cfg(windows)]
        {
            windows::validate_file(&self.file)?;
            if Observation::of(&self.file.metadata()?)? != self.observed {
                return Err(invalid("an input file changed after metadata review"));
            }
            // Ancestor/file no-delete sharing retains the namespace while these
            // metadata handles verify both accepted spellings still name it.
            for path in [&self.supplied, &self.canonical] {
                windows::check_path(path)?;
                let file = windows::open_node(path)?;
                windows::validate_file(&file)?;
                let identity = same_file::Handle::from_file(file)?;
                if identity != self.identity {
                    return Err(invalid(
                        "an input file identity changed after metadata review",
                    ));
                }
            }
            Ok(())
        }
        #[cfg(not(windows))]
        {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "input grants require Windows",
            ))
        }
    }
}

struct Resource {
    pin: PinnedFile,
    aliases: BTreeSet<PathBuf>,
    labels: BTreeSet<&'static str>,
}

impl Resource {
    fn display(&self) -> String {
        let labels = self
            .labels
            .iter()
            .map(|key| ct_i18n::tr(key))
            .collect::<Vec<_>>()
            .join(" / ");
        // Show the same spelling that an approval adopts into the project.
        format!(
            "{labels}: {} ({} B)",
            ordinary_spelling(&self.pin.canonical).display(),
            self.pin.observed.bytes
        )
    }
}

pub struct ProjectCandidate {
    path: PathBuf,
    project: Project,
    project_file: PinnedFile,
    resources: Vec<Resource>,
}

pub struct MediaCandidate {
    paths: Vec<PathBuf>,
    resources: Vec<Resource>,
}

/// Merely preparing a candidate reads project JSON and file metadata. Resources
/// are held read-only but their payloads are neither read nor decoded here.
pub enum Candidate {
    Project(Box<ProjectCandidate>),
    Media(MediaCandidate),
}

impl Candidate {
    pub fn project(path: PathBuf) -> io::Result<Self> {
        if path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_none_or(|ext| !ext.eq_ignore_ascii_case(ct_brand::PROJECT_EXT))
        {
            return Err(invalid("choose an explicit project file"));
        }
        let mut project_file = PinnedFile::open(&path)?;
        if project_file.observed.bytes > MAX_PROJECT_BYTES as u64 {
            return Err(invalid("project JSON exceeds the 8 MiB input limit"));
        }
        let mut bytes = Vec::new();
        (&mut project_file.file)
            .take(MAX_PROJECT_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > MAX_PROJECT_BYTES || bytes.len() as u64 != project_file.observed.bytes {
            return Err(invalid(
                "project JSON did not match its complete bounded file",
            ));
        }
        project_file.validate()?;
        let json = String::from_utf8(bytes).map_err(|_| invalid("project JSON must be UTF-8"))?;
        // Resolve resources below the ordinary spelling, so the adopted document
        // saves them relative again and they compare equal to UI-chosen paths.
        let path = ordinary_spelling(&project_file.canonical);
        let mut project = Project::from_json(&json, path.parent()).map_err(|_| {
            invalid("project JSON could not be admitted by the normal project loader")
        })?;
        let labels = resource_labels(&project);
        let mut paths = BTreeSet::new();
        let mut too_many = false;
        project.for_each_path_mut(|path| {
            if !paths.contains(path) {
                if paths.len() == MAX_RESOURCES {
                    too_many = true;
                } else {
                    paths.insert(path.clone());
                }
            }
        });
        if too_many {
            return Err(invalid("project has more than 128 distinct resource paths"));
        }
        let mut resources = Vec::new();
        for path in paths {
            let pin = PinnedFile::open(&path)?;
            if pin.identity == project_file.identity {
                return Err(invalid(
                    "the project document cannot also be an input resource",
                ));
            }
            let kinds = labels
                .get(&path)
                .cloned()
                .unwrap_or_else(|| BTreeSet::from(["automation-input-resource"]));
            insert_resource(&mut resources, pin, kinds)?;
        }
        Ok(Self::Project(Box::new(ProjectCandidate {
            path,
            project,
            project_file,
            resources,
        })))
    }

    pub fn media(paths: Vec<PathBuf>) -> io::Result<Self> {
        if paths.is_empty() || paths.len() > MAX_IMPORT_FILES {
            return Err(invalid("choose between 1 and 32 explicit media files"));
        }
        let mut resources = Vec::new();
        let mut selected = Vec::new();
        for path in paths {
            let pin = PinnedFile::open(&path)?;
            // Adopt the ordinary spelling; the native lease matches it as an alias.
            let stored = ordinary_spelling(&pin.canonical);
            if !selected.contains(&stored) {
                selected.push(stored);
            }
            insert_resource(&mut resources, pin, BTreeSet::from(["replace-media-files"]))?;
        }
        Ok(Self::Media(MediaCandidate {
            paths: selected,
            resources,
        }))
    }

    pub fn resource_count(&self) -> usize {
        match self {
            Self::Project(value) => value.resources.len(),
            Self::Media(value) => value.resources.len(),
        }
    }

    pub fn display(&self) -> Vec<String> {
        match self {
            Self::Project(value) => {
                let mut result = vec![format!(
                    "{}: {} ({} B)",
                    ct_i18n::tr("prop-project"),
                    value.path.display(),
                    value.project_file.observed.bytes
                )];
                result.extend(value.resources.iter().map(Resource::display));
                result
            }
            Self::Media(value) => value.resources.iter().map(Resource::display).collect(),
        }
    }

    /// The caller confirms the complete displayed list before consuming this
    /// value. Registration is the first authorization of native resource reads.
    pub fn approve(self) -> io::Result<Approved> {
        let (path, project, project_file, media_paths, resources) = match self {
            Self::Project(value) => (
                value.path,
                Some(value.project),
                Some(value.project_file),
                Vec::new(),
                value.resources,
            ),
            Self::Media(value) => (
                value.paths[0].clone(),
                None,
                None,
                value.paths,
                value.resources,
            ),
        };
        if let Some(pin) = &project_file {
            pin.validate()?;
        }
        for resource in &resources {
            resource.pin.validate()?;
        }
        let paths = resources
            .iter()
            .flat_map(|resource| resource.aliases.iter().cloned())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let native_lease = if paths.is_empty() {
            None
        } else {
            Some(LocalInputLease::register(&paths)?)
        };
        Ok(Approved {
            path,
            project,
            project_file,
            media_paths,
            resources,
            _native_lease: native_lease,
        })
    }
}

fn insert_resource(
    resources: &mut Vec<Resource>,
    pin: PinnedFile,
    labels: BTreeSet<&'static str>,
) -> io::Result<()> {
    if let Some(existing) = resources
        .iter_mut()
        .find(|entry| entry.pin.canonical == pin.canonical)
    {
        if existing.pin.identity != pin.identity {
            return Err(invalid("one resource path changed identity during review"));
        }
        existing.aliases.insert(pin.supplied);
        existing.labels.extend(labels);
        // Existing canonical pins remain; the new alias was checked through its
        // own ancestry and is validated again during native registration.
        return Ok(());
    }
    if resources.len() == MAX_RESOURCES {
        return Err(invalid("more than 128 unique input resources"));
    }
    let aliases = BTreeSet::from([pin.supplied.clone(), pin.canonical.clone()]);
    resources.push(Resource {
        pin,
        aliases,
        labels,
    });
    Ok(())
}

fn resource_labels(project: &Project) -> BTreeMap<PathBuf, BTreeSet<&'static str>> {
    let mut result = BTreeMap::<PathBuf, BTreeSet<&'static str>>::new();
    let mut add = |path: &Path, key| {
        result.entry(path.to_owned()).or_default().insert(key);
    };
    for media in &project.media {
        add(&media.path, "replace-media-files");
        if let Some(cursor) = &media.cursor {
            add(cursor, "automation-input-cursor-data");
        }
    }
    for clip in project.timeline.clips_recursive() {
        if let Some(CursorReplacement::Custom { path, .. }) = &clip.cursor.replacement {
            add(path, "cursor-image");
        }
        if let Some(lut) = &clip.effects.lut {
            add(&lut.path, "visual-fx-lut");
        }
    }
    if let Some(watermark) = &project.settings.watermark {
        add(&watermark.path, "prop-watermark");
    }
    result
}

/// Keep this owner alive while accepted projects/imports or their asynchronous
/// readers remain in the application. Session revocation is not a release point.
pub struct Approved {
    pub path: PathBuf,
    pub project: Option<Project>,
    project_file: Option<PinnedFile>,
    media_paths: Vec<PathBuf>,
    resources: Vec<Resource>,
    _native_lease: Option<LocalInputLease>,
}

impl Approved {
    pub fn resource_count(&self) -> usize {
        self.resources.len()
    }
    pub fn media_paths(&self) -> Vec<PathBuf> {
        self.media_paths.clone()
    }
    pub fn validate(&self) -> io::Result<()> {
        if let Some(pin) = &self.project_file {
            pin.validate()?;
        }
        for resource in &self.resources {
            resource.pin.validate()?;
        }
        Ok(())
    }
    /// Call after the parsed project has been adopted. The project file is not a
    /// native read resource and must be releasable for an ordinary explicit Save.
    pub fn release_project_file(&mut self) {
        self.project_file = None;
    }
}

#[cfg(windows)]
pub(super) mod windows {
    use super::*;
    use std::os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    };
    use std::path::{Component, Prefix};
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_DEVICE, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
        FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ, FILE_TYPE_DISK, GetDriveTypeW, GetFileType,
    };

    const MAX_COMPONENTS: usize = 128;
    const MAX_WIDE_UNITS: usize = 32760;
    const FORBIDDEN_ATTRIBUTES: u32 = FILE_ATTRIBUTE_REPARSE_POINT
        | FILE_ATTRIBUTE_DEVICE
        | FILE_ATTRIBUTE_OFFLINE
        | FILE_ATTRIBUTE_RECALL_ON_OPEN
        | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;

    pub(super) fn check_path(path: &Path) -> io::Result<u8> {
        if !path.is_absolute()
            || path.as_os_str().encode_wide().count() > MAX_WIDE_UNITS
            || path.to_str().is_none()
        {
            return Err(invalid(
                "an input needs an absolute local Unicode disk path",
            ));
        }
        let mut components = path.components();
        let drive = match components.next() {
            Some(Component::Prefix(prefix)) => match prefix.kind() {
                Prefix::Disk(drive) | Prefix::VerbatimDisk(drive)
                    if drive.is_ascii_alphabetic() =>
                {
                    drive.to_ascii_uppercase()
                }
                _ => {
                    return Err(invalid(
                        "network and device namespace inputs are not allowed",
                    ));
                }
            },
            _ => return Err(invalid("an input needs a local drive-letter path")),
        };
        if !matches!(components.next(), Some(Component::RootDir)) {
            return Err(invalid("drive-relative inputs are not allowed"));
        }
        let mut count = 0;
        for component in components {
            let Component::Normal(name) = component else {
                return Err(invalid("input paths must not contain parent traversal"));
            };
            count += 1;
            let name = name
                .to_str()
                .ok_or_else(|| invalid("input paths must be Unicode"))?;
            if count > MAX_COMPONENTS
                || name.is_empty()
                || name.ends_with('.')
                || name.ends_with(' ')
                || name
                    .chars()
                    .any(|character| character < ' ' || "<>:\"/\\|?*".contains(character))
            {
                return Err(invalid("unsupported input path component"));
            }
            let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
            let numbered_device = stem
                .strip_prefix("COM")
                .or_else(|| stem.strip_prefix("LPT"))
                .is_some_and(|number| {
                    // Windows also reserves the ISO-8859-1 superscript digits.
                    // https://learn.microsoft.com/windows/win32/fileio/naming-a-file
                    let mut digits = number.chars();
                    matches!(digits.next(), Some('1'..='9' | '¹' | '²' | '³'))
                        && digits.next().is_none()
                });
            if matches!(
                stem.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            ) || numbered_device
            {
                return Err(invalid("device names are not input files"));
            }
        }
        let root = [u16::from(drive), u16::from(b':'), u16::from(b'\\'), 0];
        // SAFETY: root is a fixed, NUL-terminated UTF-16 drive root. Accept only
        // SDK DRIVE_REMOVABLE(2), FIXED(3), CDROM(5), RAMDISK(6), never REMOTE(4).
        if !matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3 | 5 | 6) {
            return Err(invalid("input drive is not an available local disk"));
        }
        Ok(drive)
    }

    pub(super) fn open_node(path: &Path) -> io::Result<File> {
        // GENERIC_READ participates in share checking; attributes-only desired
        // access would not establish the intended read/write/delete sharing pin.
        fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
    }

    fn metadata(file: &File) -> io::Result<Metadata> {
        // SAFETY: the File owns this live handle for the duration of the call.
        if unsafe { GetFileType(file.as_raw_handle()) } != FILE_TYPE_DISK {
            return Err(invalid("input is not a regular local disk object"));
        }
        let metadata = file.metadata()?;
        if metadata.file_attributes() & FORBIDDEN_ATTRIBUTES != 0 {
            return Err(invalid(
                "reparse, device, offline and recall-on-access inputs are not allowed",
            ));
        }
        Ok(metadata)
    }

    pub(super) fn validate_file(file: &File) -> io::Result<()> {
        if !metadata(file)?.is_file() {
            return Err(invalid("input must be a regular file"));
        }
        Ok(())
    }

    pub(in crate::automation) fn pin_directories(parent: &Path) -> io::Result<Vec<File>> {
        check_path(parent)?;
        let mut ancestors = Vec::new();
        // Inspect and pin root-to-leaf. No canonicalization or file open is
        // allowed to traverse a descendant before its parent was admitted.
        for ancestor in parent.ancestors().collect::<Vec<_>>().into_iter().rev() {
            // Deny directory deletion/replacement, while allowing ordinary child
            // publication (Save/Export rename). Denying WRITE here also blocks
            // renames of unrelated children on Windows. Each descendant remains
            // present under a no-delete pin; payload files still deny WRITE too.
            let file = fs::OpenOptions::new()
                .read(true)
                .share_mode(
                    FILE_SHARE_READ | windows_sys::Win32::Storage::FileSystem::FILE_SHARE_WRITE,
                )
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
                .open(ancestor)?;
            if !metadata(&file)?.is_dir() {
                return Err(invalid("input ancestor is not an ordinary local directory"));
            }
            ancestors.push(file);
        }
        Ok(ancestors)
    }

    pub(super) fn pin(path: &Path) -> io::Result<PinnedFile> {
        let drive = check_path(path)?;
        let parent = path
            .parent()
            .ok_or_else(|| invalid("input file has no parent"))?;
        let ancestors = pin_directories(parent)?;
        let file = open_node(path)?;
        validate_file(&file)?;
        let observed = Observation::of(&file.metadata()?)?;
        let identity = same_file::Handle::from_file(file.try_clone()?)?;
        let canonical = fs::canonicalize(path)?;
        if check_path(&canonical)? != drive {
            return Err(invalid(
                "substituted or redirected drive paths are not allowed",
            ));
        }
        if same_file::Handle::from_path(&canonical)? != identity {
            return Err(invalid("input changed identity during canonicalization"));
        }
        let pin = PinnedFile {
            supplied: path.to_owned(),
            canonical,
            file,
            identity,
            observed,
            _ancestors: ancestors,
        };
        pin.validate()?;
        Ok(pin)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::test_failure_artifacts::FailureArtifacts;
    use ct_model::{
        Clip, ClipSource, MediaId, MediaInfo, MediaItem, Time, effects::LutFilter,
        project::Watermark,
    };

    #[test]
    fn metadata_inventory_preserves_ids_and_pins_every_declared_resource_without_decoding() {
        let directory = FailureArtifacts::new("ct-g8-input-metadata-");
        let assets = directory.path().join("assets");
        fs::create_dir(&assets).unwrap();
        let payload = assets.join("not-a-decoder-input.bin");
        let cursor = assets.join("pointer.data");
        fs::write(&payload, b"not a movie, image or LUT").unwrap();
        fs::write(&cursor, b"not a cursor recording").unwrap();
        let mut project = Project::default();
        project.media.push(MediaItem {
            id: MediaId(73),
            path: payload.clone(),
            name: "owned metadata".into(),
            info: MediaInfo {
                duration: Time::from_millis(1000),
                container: "metadata".into(),
                video: Vec::new(),
                audio: Vec::new(),
                file_size: 24,
                is_still_image: false,
            },
            cursor: Some(cursor.clone()),
            provenance: None,
        });
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_millis(1000),
            ClipSource::Color([1, 2, 3, 255]),
            Time::ZERO,
            None,
        );
        clip.cursor.replacement = Some(CursorReplacement::Custom {
            path: payload.clone(),
            hotspot: [0.5, 0.5],
        });
        clip.effects.lut = Some(LutFilter {
            path: payload.clone(),
            strength: 0.5,
        });
        let clip_id = project.timeline.insert_clip(0, clip).unwrap();
        project.settings.watermark = Some(Watermark {
            path: payload.clone(),
            ..Default::default()
        });
        let path = directory.path().join("input.ctproj");
        let json = project.to_json(Some(directory.path())).unwrap();
        fs::write(&path, &json).unwrap();
        let candidate = Candidate::project(path.clone()).unwrap();
        assert_eq!(candidate.resource_count(), 2);
        assert_eq!(candidate.display().len(), 3);
        let Candidate::Project(value) = &candidate else {
            unreachable!()
        };
        // Resources resolve below the ordinary spelling of the canonical project.
        let canonical = ordinary_spelling(&fs::canonicalize(&path).unwrap());
        assert_eq!(
            value.project,
            Project::from_json(&json, canonical.parent()).unwrap()
        );
        assert_eq!(value.project.media[0].id, MediaId(73));
        assert_eq!(value.project.timeline.clip(clip_id).unwrap().id, clip_id);
        let resource = value
            .resources
            .iter()
            .find(|r| r.pin.canonical.file_name() == payload.file_name())
            .unwrap();
        assert_eq!(
            resource.labels,
            BTreeSet::from([
                "replace-media-files",
                "cursor-image",
                "visual-fx-lut",
                "prop-watermark"
            ])
        );
        assert!(fs::OpenOptions::new().write(true).open(&payload).is_err());
        assert!(fs::remove_file(&cursor).is_err());
        let moved = directory.path().join("moved-assets");
        assert!(fs::rename(&assets, &moved).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), json);
        drop(candidate);
        assert!(fs::OpenOptions::new().write(true).open(&payload).is_ok());
        fs::rename(&assets, &moved).unwrap();
        fs::rename(&moved, &assets).unwrap();
        // No approval was performed: no process-lifetime native lease exists.
        directory.close().unwrap();
    }

    #[test]
    fn ordinary_spelling_strips_only_reversible_extended_length_prefixes() {
        for (input, expected) in [
            (r"\\?\C:\Work\proj\new.ctproj", r"C:\Work\proj\new.ctproj"),
            (r"\\?\C:\", r"C:\"),
            (
                r"\\?\UNC\server\share\media\a.mp4",
                r"\\server\share\media\a.mp4",
            ),
            (r"C:\Work\a.mp4", r"C:\Work\a.mp4"),
            (r"\\server\share\a.mp4", r"\\server\share\a.mp4"),
        ] {
            assert_eq!(ordinary_spelling(Path::new(input)), Path::new(expected));
        }
        // Win32 parsing would trim, split or map these, so they stay verbatim.
        for kept in [
            r"\\?\C:\Work\trailing.",
            r"\\?\C:\Work\space ",
            r"\\?\C:\Work\NUL.txt",
            r"\\?\C:\Work\com1",
            r"\\?\C:\Work\LPT¹.bin",
            r"\\?\C:\Work\a/b.mp4",
            r"\\?\C:\Work\..\a.mp4",
            r"\\?\C:\Work\.\a.mp4",
            r"\\?\UNC\server\con\a.mp4",
            r"\\?\GLOBALROOT\Device\HarddiskVolume1\a.mp4",
            r"\\?\Volume{00000000-0000-0000-0000-000000000000}\a.mp4",
        ] {
            assert_eq!(ordinary_spelling(Path::new(kept)), Path::new(kept));
        }
    }

    #[test]
    fn long_paths_keep_the_extended_spelling_but_still_compare_equal() {
        // C:\ plus one long name: the ordinary text has exactly `units` units.
        let ordinary = |units: usize| format!(r"C:\{}", "n".repeat(units - 3));
        let below = ordinary(ORDINARY_PATH_LIMIT - 1);
        assert_eq!(
            ordinary_spelling(Path::new(&format!(r"\\?\{below}"))),
            Path::new(&below)
        );
        for units in [ORDINARY_PATH_LIMIT, 259, 260, 400] {
            let verbatim = format!(r"\\?\{}", ordinary(units));
            assert_eq!(
                ordinary_spelling(Path::new(&verbatim)),
                Path::new(&verbatim),
                "{units} units must keep the spelling that raw Win32 calls accept"
            );
            assert!(same_spelling(
                Path::new(&verbatim),
                Path::new(&ordinary(units))
            ));
        }
        // Non-ASCII names count in UTF-16 units, not bytes.
        let wide = format!(r"C:\{}", "ü".repeat(ORDINARY_PATH_LIMIT - 4));
        assert_eq!(
            ordinary_spelling(Path::new(&format!(r"\\?\{wide}"))),
            Path::new(&wide)
        );
        let long_unc = format!(r"\\?\UNC\server\share\{}", "u".repeat(300));
        assert_eq!(
            ordinary_spelling(Path::new(&long_unc)),
            Path::new(&long_unc)
        );
        assert!(same_spelling(
            Path::new(&long_unc),
            Path::new(&format!(r"\\server\share\{}", "u".repeat(300)))
        ));
        // Only a reversible prefix is ignored; other spellings stay distinct.
        assert!(!same_spelling(
            Path::new(r"\\?\C:\Work\NUL.txt"),
            Path::new(r"C:\Work\NUL.txt")
        ));
        assert!(!same_spelling(
            Path::new(r"C:\Work\a.mp4"),
            Path::new(r"C:\Work\b.mp4")
        ));
    }

    #[test]
    fn candidates_adopt_ordinary_spellings_for_documents_and_resources() {
        let directory = FailureArtifacts::new("ct-g8-input-spelling-");
        let root = ordinary_spelling(&fs::canonicalize(directory.path()).unwrap());
        assert!(!root.to_string_lossy().starts_with(r"\\?\"));
        let payload = directory.path().join("source.bin");
        fs::write(&payload, b"generated payload").unwrap();
        let mut project = Project::default();
        project.media.push(MediaItem {
            id: MediaId(5),
            path: payload.clone(),
            name: "generated".into(),
            info: MediaInfo {
                duration: Time::from_millis(1000),
                container: "metadata".into(),
                video: Vec::new(),
                audio: Vec::new(),
                file_size: 17,
                is_still_image: false,
            },
            cursor: None,
            provenance: None,
        });
        let path = directory.path().join("spelling.ctproj");
        fs::write(&path, project.to_json(Some(directory.path())).unwrap()).unwrap();
        let candidate = Candidate::project(path).unwrap();
        let Candidate::Project(value) = &candidate else {
            unreachable!()
        };
        // Pins keep the canonical spelling; the adopted document does not.
        assert!(
            value
                .project_file
                .canonical
                .to_string_lossy()
                .starts_with(r"\\?\")
        );
        assert_eq!(value.path, root.join("spelling.ctproj"));
        assert_eq!(value.project.media[0].path, root.join("source.bin"));
        drop(candidate);
        let candidate = Candidate::media(vec![payload.clone(), payload]).unwrap();
        let Candidate::Media(value) = &candidate else {
            unreachable!()
        };
        assert_eq!(value.paths, vec![root.join("source.bin")]);
        drop(candidate);
        directory.close().unwrap();
    }

    #[test]
    fn bounded_missing_network_and_junction_inputs_refuse_before_approval() {
        use std::os::windows::process::CommandExt;
        let directory = FailureArtifacts::new("ct-g8-input-refusal-");
        let payload = directory.path().join("owned.bin");
        fs::write(&payload, b"owned bytes").unwrap();
        assert!(Candidate::media(vec![payload.clone(); MAX_IMPORT_FILES + 1]).is_err());
        assert!(Candidate::media(vec![directory.path().join("missing.bin")]).is_err());
        assert!(Candidate::media(vec![PathBuf::from(r"\\localhost\share\file.bin")]).is_err());
        assert!(Candidate::media(vec![PathBuf::from(r"C:\NUL")]).is_err());
        // Syntax-only checks: these must refuse before any device handle opens.
        for name in ["COM1", "COM¹.txt", "LPT²", "LPT³.bin"] {
            assert!(windows::check_path(&PathBuf::from(format!("C:/owned/{name}"))).is_err());
        }
        let oversized = directory.path().join("oversized.ctproj");
        File::create(&oversized)
            .unwrap()
            .set_len(MAX_PROJECT_BYTES as u64 + 1)
            .unwrap();
        assert!(Candidate::project(oversized).is_err());
        let target = directory.path().join("target");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("source.bin"), b"junction target bytes").unwrap();
        let alias = directory.path().join("alias");
        let script = directory.path().join("junction.ps1");
        fs::write(&script,b"param([string]$Link,[string]$Target)\n$ErrorActionPreference='Stop'\nNew-Item -ItemType Junction -Path $Link -Value $Target | Out-Null\n").unwrap();
        let result = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(&script)
            .arg(&alias)
            .arg(&target)
            .creation_flags(0x08000000)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "owned junction fixture: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(Candidate::media(vec![alias.join("source.bin")]).is_err());
        assert_eq!(
            fs::read(target.join("source.bin")).unwrap(),
            b"junction target bytes"
        );
        let candidate = Candidate::media(vec![payload.clone(), payload.clone()]).unwrap();
        assert_eq!(candidate.resource_count(), 1);
        drop(candidate);
        fs::remove_dir(&alias).unwrap();
        directory.close().unwrap();
    }
}
