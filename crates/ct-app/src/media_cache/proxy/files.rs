use super::*;
use std::time::SystemTime;

pub(super) const OWNER: &str = "owner.json";
pub(super) const MANIFEST: &str = "manifest.json";
pub(super) const VIDEO: &str = "video.mkv";
pub(super) const INDEX: &str = "index.bin";
pub(super) const LEASE: &str = "lease";
pub(super) const RETIRED: &str = "retired";
pub(super) const RETIRE_MAGIC: &[u8; 0] = b"";
const LEASE_MAGIC: &[u8; 8] = b"CTLEASE1";
const MAX_HEADER: u64 = 64 * 1024;
pub(super) const HEADER_RESERVE: u64 = 2 * MAX_HEADER + 64;
const FILES: [&str; 6] = [OWNER, MANIFEST, VIDEO, INDEX, LEASE, RETIRED];

#[derive(Serialize, Deserialize)]
pub(in crate::media_cache) struct Owner {
    pub version: u32,
    pub id: String,
    pub key: Key,
    pub info: MediaInfo,
    pub reserved: u64,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Manifest {
    pub version: u32,
    pub id: String,
    pub video_bytes: u64,
    pub index_bytes: u64,
}

pub(in crate::media_cache) struct Bundle {
    pub path: PathBuf,
    pub owner: Owner,
    pub accounted: u64,
    pub modified: SystemTime,
    pub ready: bool,
    pub retired: bool,
    exclusive: Option<File>,
}

impl Bundle {
    pub fn active(&self) -> bool {
        self.exclusive.is_none()
    }
    pub fn revision_path(&self, config: &CacheConfig) -> PathBuf {
        revision::path(config, &self.owner.key.source)
    }
    pub fn retire(&mut self) -> io::Result<()> {
        if !self.retired {
            write_bytes(&self.path.join(RETIRED), RETIRE_MAGIC)?;
            self.retired = true;
        }
        Ok(())
    }
    pub fn remove(&mut self) -> io::Result<bool> {
        if self.active() {
            return Ok(false);
        }
        // No recursive removal: every child must be one of this format's plain
        // files. Foreign entries, links and reparse points stop reclamation.
        let mut paths = Vec::new();
        for entry in fs::read_dir(&self.path)? {
            let entry = entry?;
            if !entry
                .file_name()
                .to_str()
                .is_some_and(|name| FILES.contains(&name))
                || !budget::plain_file(&entry.path())
            {
                return Ok(false);
            }
            paths.push(entry.path());
        }
        // Keep ownership/lease metadata until payload deletion succeeds. A
        // blocked video must remain identifiable by the next cleanup attempt.
        const ORDER: [&str; 6] = [VIDEO, INDEX, MANIFEST, RETIRED, OWNER, LEASE];
        paths.sort_by_key(|path| {
            ORDER
                .iter()
                .position(|name| path.file_name() == Some(std::ffi::OsStr::new(name)))
                .expect("all children were validated above")
        });
        drop(self.exclusive.take());
        // Budget guard excludes a new lease between unlock and removal.
        for path in paths {
            fs::remove_file(path)?;
        }
        fs::remove_dir(&self.path)?;
        Ok(true)
    }
}

pub(super) fn namespace(config: &CacheConfig) -> PathBuf {
    config.directory.join("proxies-v1")
}

fn id_valid(id: &str) -> bool {
    id.len() == 26
        && id.starts_with("b-")
        && id[2..].bytes().all(|byte| byte.is_ascii_alphanumeric())
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "unrecognized proxy bundle")
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> io::Result<T> {
    if !budget::plain_file(path) {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_HEADER + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_HEADER {
        return Err(invalid());
    }
    serde_json::from_slice(&bytes).map_err(io::Error::other)
}

pub(super) fn write_bytes(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

pub(super) fn write_new(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let bytes = serde_json::to_vec(value).map_err(io::Error::other)?;
    if bytes.len() as u64 > MAX_HEADER {
        return Err(invalid());
    }
    write_bytes(path, &bytes)
}

pub(super) fn create_lease(path: &Path) -> io::Result<File> {
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(LEASE_MAGIC)?;
    file.sync_all()?;
    file.try_lock().map_err(budget::lock_error)?;
    Ok(file)
}

fn open_lease(path: &Path) -> io::Result<File> {
    if !budget::plain_file(path) {
        return Err(invalid());
    }
    let file = OpenOptions::new().read(true).write(true).open(path)?;
    if file.metadata()?.len() != 8 {
        return Err(invalid());
    }
    Ok(file)
}

fn validate_lease(file: &mut File) -> io::Result<()> {
    let mut magic = [0; 8];
    file.read_exact(&mut magic)?;
    if &magic != LEASE_MAGIC {
        return Err(invalid());
    }
    Ok(())
}

fn lease(path: &Path) -> io::Result<File> {
    let mut file = open_lease(path)?;
    validate_lease(&mut file)?;
    Ok(file)
}

fn owner(path: &Path) -> io::Result<Owner> {
    if !storage::plain_directory(path) {
        return Err(invalid());
    }
    let owner: Owner = read_json(&path.join(OWNER))?;
    if owner.version != 1
        || !id_valid(&owner.id)
        || path.file_name().and_then(|n| n.to_str()) != Some(&owner.id)
        || owner.reserved <= HEADER_RESERVE
        || !owner.key.source.is_absolute()
        || !match owner.key.asset {
            Asset::Proxy { profile, stream } => {
                Profile::from_cache_id(profile).is_some()
                    && owner.info.video_stream(stream).is_some()
            }
            Asset::BackgroundMask {
                stream, start, end, ..
            } => start < end && owner.info.video_stream(stream).is_some(),
            _ => false,
        }
    {
        return Err(invalid());
    }
    Ok(owner)
}

pub(in crate::media_cache) fn inventory(config: &CacheConfig) -> io::Result<Vec<Bundle>> {
    let directory = namespace(config);
    if !storage::plain_directory(&directory) {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        if !storage::plain_directory(&path)
            || !path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(id_valid)
        {
            continue;
        }
        let Ok(mut lease) = open_lease(&path.join(LEASE)) else {
            continue;
        };
        let Ok(owner) = owner(&path) else {
            continue;
        };
        let exclusive = match lease.try_lock() {
            Ok(()) => {
                if validate_lease(&mut lease).is_err() {
                    continue;
                }
                Some(lease)
            }
            // Windows exclusive byte-range locks also prohibit reading magic.
            // A bounded valid Owner plus an eight-byte plain locked lease is
            // conservatively active: account its reservation, never delete it.
            Err(std::fs::TryLockError::WouldBlock) => None,
            Err(std::fs::TryLockError::Error(error)) => return Err(error),
        };
        let ready = read_json::<Manifest>(&path.join(MANIFEST))
            .is_ok_and(|m| m.version == 1 && m.id == owner.id);
        let retired = budget::plain_file(&path.join(RETIRED))
            && fs::metadata(path.join(RETIRED)).is_ok_and(|m| m.len() == 0);
        let bytes = FILES
            .iter()
            .filter_map(|file| fs::symlink_metadata(path.join(file)).ok())
            .fold(0_u64, |sum, m| sum.saturating_add(m.len()));
        let accounted = if ready {
            bytes
        } else {
            owner.reserved.max(bytes)
        };
        out.push(Bundle {
            modified: entry.metadata()?.modified()?,
            path,
            owner,
            accounted,
            ready,
            retired,
            exclusive,
        });
    }
    Ok(out)
}

pub(super) fn load(path: &Path, key: &Key, info: &MediaInfo) -> io::Result<Ready> {
    let owner = owner(path)?;
    if owner.key != *key || owner.info != *info || path.join(RETIRED).exists() {
        return Err(invalid());
    }
    let lease = lease(&path.join(LEASE))?;
    lease.try_lock_shared().map_err(budget::lock_error)?;
    let manifest: Manifest = read_json(&path.join(MANIFEST))?;
    if manifest.version != 1
        || manifest.id != owner.id
        || manifest.index_bytes > ct_media::proxy::MAX_INDEX_BYTES as u64
        || !budget::plain_file(&path.join(INDEX))
        || !budget::plain_file(&path.join(VIDEO))
        || fs::metadata(path.join(INDEX))?.len() != manifest.index_bytes
        || fs::metadata(path.join(VIDEO))?.len() != manifest.video_bytes
    {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    File::open(path.join(INDEX))?
        .take(ct_media::proxy::MAX_INDEX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    let index = Arc::new(ProxyIndex::decode(&bytes).map_err(io::Error::other)?);
    let (stream, profile) = match key.asset {
        Asset::Proxy { stream, profile } => (stream, profile),
        // Masks are derived at the default profile's size.
        Asset::BackgroundMask { stream, .. } => (stream, Profile::default().cache_id()),
        _ => return Err(invalid()),
    };
    if index.profile().cache_id() != profile
        || index.original_stream_index() != stream
        || index.video_bytes() != manifest.video_bytes
    {
        return Err(invalid());
    }
    Ok(Ready {
        path: path.join(VIDEO),
        index,
        lease: Arc::new(lease),
    })
}
