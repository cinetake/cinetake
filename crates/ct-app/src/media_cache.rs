//! Optional bounded disk cache. Only worker threads read or write media assets.
use ct_media::{VideoFrame, Waveform};
use ct_model::Time;
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

mod budget;
mod legacy;
#[cfg(test)]
pub(crate) mod observation;
pub mod proxy;
mod revision;
mod storage;
mod ticket;
pub(crate) mod transaction;
pub use ticket::RefreshTicket;
#[cfg(test)]
mod reload_tests;
#[cfg(test)]
mod tests;

pub(crate) fn namespace_directory(directory: &Path) -> PathBuf {
    storage::namespace_directory(directory)
}

pub(crate) fn is_plain_directory(directory: &Path) -> bool {
    storage::plain_directory(directory)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheConfig {
    pub directory: PathBuf,
    pub max_bytes: u64,
}

#[derive(Default)]
struct Configuration {
    epoch: u64,
    value: Option<CacheConfig>,
}

#[cfg(test)]
type PublishHook = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone, Default)]
pub struct MediaCache {
    config: Arc<Mutex<Configuration>>,
    writes: Arc<Mutex<()>>,
    tickets: Arc<ticket::Tickets>,
    #[cfg(test)]
    before_persist: Arc<Mutex<Option<PublishHook>>>,
    #[cfg(test)]
    before_revision_create: Arc<Mutex<Option<PublishHook>>>,
    #[cfg(test)]
    observer: Arc<Mutex<Option<observation::Observer>>>,
}

/// Cache file names hash the derived `Hash`, which includes each variant's
/// declaration index. Variants may only be appended: reordering or inserting one
/// renames existing files, which then no longer count toward the cache budget.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Hash)]
enum Asset {
    Thumbnail {
        stream: Option<usize>,
        at: Time,
        size: [u32; 2],
    },
    /// Peaks computed before timestamp gaps were placed at source time. Such
    /// files are recognized so they count toward the budget and get evicted, but
    /// are never read or written.
    Waveform {
        stream: usize,
        buckets: u32,
    },
    Proxy {
        stream: usize,
        profile: u32,
    },
    /// A thumbnail turned upright by its stream's display rotation (a quarter turn).
    /// Unrotated thumbnails keep the original variant and their cached files.
    RotatedThumbnail {
        stream: Option<usize>,
        at: Time,
        size: [u32; 2],
        rotation: i32,
    },
    /// Peaks indexed by source time: a timestamp gap reads as silence.
    PlacedWaveform {
        stream: usize,
        buckets: u32,
    },
    /// A background removal mask of the pictures shown during `start..end`: a
    /// derived indexed video in the proxy bundle format.
    BackgroundMask {
        stream: usize,
        /// SHA-256 of the model that computed it.
        model: [u8; 32],
        start: Time,
        end: Time,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Hash)]
struct Key {
    source: PathBuf,
    bytes: u64,
    modified_ns: u128,
    asset: Asset,
    revision: String,
}

impl Key {
    fn new(path: &Path, asset: Asset) -> Option<Self> {
        let source = path.canonicalize().ok()?;
        let meta = source.metadata().ok()?;
        let modified_ns = meta
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_nanos();
        Some(Self {
            source,
            bytes: meta.len(),
            modified_ns,
            asset,
            revision: String::new(),
        })
    }
}

impl MediaCache {
    /// Cache epochs are local to this configuration owner, not globally unique.
    pub(crate) fn same_owner(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.config, &other.config)
    }

    /// Creates a request token without inspecting the filesystem.
    pub fn refresh_ticket(&self, path: &Path) -> RefreshTicket {
        self.tickets.create(path)
    }

    fn prepare(
        &self,
        path: &Path,
        asset: Asset,
        ticket: Option<&RefreshTicket>,
    ) -> Option<(u64, CacheConfig, Key)> {
        self.prepare_with_policy(path, asset, ticket, ticket::Policy::Observe)
    }

    fn prepare_with_policy(
        &self,
        path: &Path,
        asset: Asset,
        ticket: Option<&RefreshTicket>,
        policy: ticket::Policy<'_>,
    ) -> Option<(u64, CacheConfig, Key)> {
        let (epoch, config) = self.snapshot()?;
        if !policy.valid(self, epoch) {
            return None;
        }
        let mut key = Key::new(path, asset)?;
        key.revision = match ticket {
            Some(ticket) => ticket.token(self, epoch, &config, path, &key.source, policy)?,
            None => match revision::current(&config, &key.source).ok()? {
                Some(token) => token,
                None => {
                    let _writer = self.writes.lock().ok()?;
                    if !self.is_current(epoch) {
                        return None;
                    }
                    let valid = || policy.valid(self, epoch);
                    let (token, changed) =
                        self.revision_token(&config, &key.source, false, &valid)?;
                    self.finish_revision(&config, &key.source, &token, changed, &valid)?;
                    token
                }
            },
        };
        Some((epoch, config, key))
    }

    fn is_current(&self, epoch: u64) -> bool {
        self.config
            .lock()
            .is_ok_and(|current| current.epoch == epoch)
    }

    fn revision_token(
        &self,
        config: &CacheConfig,
        source: &Path,
        rotate: bool,
        valid: &dyn Fn() -> bool,
    ) -> Option<(String, bool)> {
        revision::prepare(config, source, rotate, valid, || {
            #[cfg(test)]
            if let Some(hook) = self
                .before_revision_create
                .lock()
                .ok()
                .and_then(|hook| hook.clone())
            {
                hook();
            }
        })
        .ok()
    }

    fn finish_revision(
        &self,
        config: &CacheConfig,
        source: &Path,
        token: &str,
        changed: bool,
        valid: &dyn Fn() -> bool,
    ) -> Option<()> {
        if changed {
            #[cfg(test)]
            self.observe(observation::Event::RevisionPublished);
            if !valid() {
                return None;
            }
            storage::prune(config).ok()?;
        }
        if !valid() || revision::current(config, source).ok().flatten().as_deref() != Some(token) {
            return None;
        }
        Some(())
    }

    pub fn configure(&self, config: Option<CacheConfig>) {
        let mut current = self
            .config
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if current.value == config {
            return;
        }
        current.epoch += 1;
        current.value = config.clone();
        let epoch = current.epoch;
        drop(current);
        if let Some(config) = config {
            let cache = self.clone();
            // Pruning a newly lowered limit does not wait for another decoded asset.
            if let Err(error) = std::thread::Builder::new()
                .name("media-cache-prune".into())
                .spawn(move || {
                    #[cfg(test)]
                    cache.observe(observation::Event::PruneQueued(epoch));
                    cache.prune_configured(epoch, &config);
                    #[cfg(test)]
                    cache.observe(observation::Event::PruneFinished(epoch));
                })
            {
                log::debug!("media cache pruning unavailable: {error}");
            }
        }
    }

    fn prune_configured(&self, epoch: u64, config: &CacheConfig) {
        let Ok(_writer) = self.writes.lock() else {
            return;
        };
        if self
            .config
            .lock()
            .is_ok_and(|current| current.epoch == epoch)
            && let Err(error) = storage::prune_observed(config, || {
                #[cfg(test)]
                self.observe(observation::Event::PruneLocked(epoch));
            })
        {
            log::debug!("media cache pruning unavailable: {error}");
        }
    }

    fn snapshot(&self) -> Option<(u64, CacheConfig)> {
        let current = self.config.lock().ok()?;
        current
            .value
            .clone()
            .filter(|config| config.max_bytes > 0)
            .map(|config| (current.epoch, config))
    }

    pub fn thumbnail(
        &self,
        path: &Path,
        at: Time,
        size: [u32; 2],
        compute: impl FnOnce() -> Result<VideoFrame, String>,
    ) -> Result<VideoFrame, String> {
        self.thumbnail_stream(path, None, at, size, compute)
    }

    pub fn thumbnail_stream(
        &self,
        path: &Path,
        stream: Option<usize>,
        at: Time,
        size: [u32; 2],
        compute: impl FnOnce() -> Result<VideoFrame, String>,
    ) -> Result<VideoFrame, String> {
        self.thumbnail_stream_with_ticket(path, stream, at, size, None, compute)
    }

    pub fn thumbnail_stream_with_ticket(
        &self,
        path: &Path,
        stream: Option<usize>,
        at: Time,
        size: [u32; 2],
        ticket: Option<&RefreshTicket>,
        compute: impl FnOnce() -> Result<VideoFrame, String>,
    ) -> Result<VideoFrame, String> {
        self.thumbnail_display_with_ticket(path, stream, at, 0, size, ticket, compute)
    }

    /// A thumbnail shown upright for a stream with this clockwise display rotation.
    /// The rotation is part of the cache identity.
    #[allow(clippy::too_many_arguments)]
    pub fn thumbnail_display_with_ticket(
        &self,
        path: &Path,
        stream: Option<usize>,
        at: Time,
        rotation: i32,
        size: [u32; 2],
        ticket: Option<&RefreshTicket>,
        compute: impl FnOnce() -> Result<VideoFrame, String>,
    ) -> Result<VideoFrame, String> {
        let asset = match rotation.rem_euclid(360) {
            rotation @ (90 | 180 | 270) => Asset::RotatedThumbnail {
                stream,
                at,
                size,
                rotation,
            },
            _ => Asset::Thumbnail { stream, at, size },
        };
        let prepared = self.prepare(path, asset, ticket);
        if let Some((_, config, key)) = &prepared
            && let Some((storage::Metadata::Thumbnail { width, height, pts }, rgba)) =
                storage::read(config, key)
        {
            return Ok(VideoFrame {
                width,
                height,
                pts,
                rgba,
            });
        }
        let frame = compute()?;
        if let Some((epoch, config, key)) = prepared {
            self.store(
                epoch,
                &config,
                &key,
                storage::Metadata::Thumbnail {
                    width: frame.width,
                    height: frame.height,
                    pts: frame.pts,
                },
                &frame.rgba,
            );
        }
        Ok(frame)
    }

    pub fn waveform(
        &self,
        path: &Path,
        stream: usize,
        buckets: u32,
        compute: impl FnOnce() -> Result<Waveform, String>,
    ) -> Result<Waveform, String> {
        self.waveform_with_ticket(path, stream, buckets, None, compute)
    }

    pub fn waveform_with_ticket(
        &self,
        path: &Path,
        stream: usize,
        buckets: u32,
        ticket: Option<&RefreshTicket>,
        compute: impl FnOnce() -> Result<Waveform, String>,
    ) -> Result<Waveform, String> {
        let prepared = self.prepare(path, Asset::PlacedWaveform { stream, buckets }, ticket);
        if let Some((_, config, key)) = &prepared
            && let Some((storage::Metadata::Waveform { buckets_per_second }, peaks)) =
                storage::read(config, key)
        {
            return Ok(Waveform {
                buckets_per_second,
                peaks,
            });
        }
        let waveform = compute()?;
        if let Some((epoch, config, key)) = prepared {
            self.store(
                epoch,
                &config,
                &key,
                storage::Metadata::Waveform {
                    buckets_per_second: waveform.buckets_per_second,
                },
                &waveform.peaks,
            );
        }
        Ok(waveform)
    }

    fn store(
        &self,
        epoch: u64,
        config: &CacheConfig,
        key: &Key,
        metadata: storage::Metadata,
        bytes: &[u8],
    ) {
        let Ok(_writer) = self.writes.lock() else {
            return;
        };
        // The source might have been replaced while its decoder was working.
        let Some(mut current) = Key::new(&key.source, key.asset.clone()) else {
            return;
        };
        current.revision = key.revision.clone();
        if &current != key
            || revision::current(config, &key.source)
                .ok()
                .flatten()
                .as_ref()
                != Some(&key.revision)
        {
            return;
        }
        // Admit this source/configuration before taking the cross-instance disk
        // lock. An admitted old writer must not prevent a newer explicit refresh
        // from rotating its revision while the old publication is delayed.
        let result = self.publish_current(epoch, || {
            storage::write(config, key, metadata, bytes, |temporary, destination| {
                // storage holds the shared budget lock here; revision rotation
                // uses that same lock. Recheck after any publication delay.
                if revision::current(config, &key.source)?.as_ref() != Some(&key.revision) {
                    return Ok(false);
                }
                temporary
                    .persist(destination)
                    .map_err(|error| error.error)?;
                Ok(true)
            })
        });
        if let Err(error) = result {
            log::debug!("media cache unavailable: {error}");
        }
    }

    fn publish_current(
        &self,
        epoch: u64,
        publish: impl FnOnce() -> std::io::Result<()>,
    ) -> std::io::Result<bool> {
        let current = self
            .config
            .lock()
            .map_err(|_| std::io::Error::other("cache configuration poisoned"))?;
        if current.epoch != epoch {
            return Ok(false);
        }
        // The epoch check is the publication-start boundary. A publication already
        // started may finish after Apply switches folders; older work that has not
        // reached this boundary is discarded. Never hold the UI configuration lock
        // during filesystem I/O (the selected cache may be on a slow network disk).
        drop(current);
        #[cfg(test)]
        if let Some(hook) = self
            .before_persist
            .lock()
            .ok()
            .and_then(|hook| hook.clone())
        {
            hook();
        }
        publish()?;
        Ok(true)
    }
}
