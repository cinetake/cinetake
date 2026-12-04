//! Immutable proxy bundles and shared cache-budget admission; worker-thread only.
use super::{Asset, CacheConfig, Key, MediaCache, RefreshTicket, budget, revision, storage};
use ct_media::proxy::{Limits, Profile, Progress, ProxyIndex};
use ct_model::MediaInfo;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

mod files;
use super::transaction::Stage;
pub(super) use files::inventory;
use files::*;

pub struct Ready {
    pub path: PathBuf,
    pub index: Arc<ProxyIndex>,
    pub lease: Arc<dyn Send + Sync>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Disabled,
    Busy,
    Budget,
    Stale,
    Cancelled,
    Storage(String),
    Generation(String),
    WorkerFailed,
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        if error.kind() == io::ErrorKind::WouldBlock {
            Self::Busy
        } else {
            Self::Storage(error.to_string())
        }
    }
}

impl MediaCache {
    /// Configuration identity is cheap to query on UI; all file work below is not.
    pub fn proxy_epoch(&self) -> Option<u64> {
        self.snapshot().map(|(epoch, _)| epoch)
    }

    /// Uses the same explicit-refresh ticket as thumbnail and waveform jobs,
    /// including when an old persisted proxy would otherwise be a cache hit.
    pub fn proxy_video(
        &self,
        source: &Path,
        info: &MediaInfo,
        stream: usize,
        ticket: Option<&RefreshTicket>,
        cancel: &dyn Fn() -> bool,
        progress: impl FnMut(Progress),
    ) -> Result<Ready, Failure> {
        self.proxy_video_with_profile(
            source,
            info,
            stream,
            Profile::default(),
            ticket,
            cancel,
            progress,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn proxy_video_with_profile(
        &self,
        source: &Path,
        info: &MediaInfo,
        stream: usize,
        profile: Profile,
        ticket: Option<&RefreshTicket>,
        cancel: &dyn Fn() -> bool,
        progress: impl FnMut(Progress),
    ) -> Result<Ready, Failure> {
        self.proxy_video_replacing_rejected(
            source, info, stream, profile, ticket, None, cancel, progress,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn proxy_video_replacing_rejected(
        &self,
        source: &Path,
        info: &MediaInfo,
        stream: usize,
        profile: Profile,
        ticket: Option<&RefreshTicket>,
        rejected: Option<&Path>,
        cancel: &dyn Fn() -> bool,
        progress: impl FnMut(Progress),
    ) -> Result<Ready, Failure> {
        self.bundle(
            source,
            info,
            Asset::Proxy {
                stream,
                profile: profile.cache_id(),
            },
            ticket,
            rejected,
            cancel,
            |video, limits, interrupted| {
                ct_media::proxy::generate_with_profile(
                    source,
                    stream,
                    video,
                    profile,
                    limits,
                    interrupted,
                    progress,
                )
            },
        )
    }

    /// The background removal mask of the pictures of `stream` shown during `span`,
    /// computed by `derive` (in source order, lead pictures included) unless a
    /// matching mask is cached. Masks share the proxies' storage, budget, leases,
    /// publication and staleness rules; `model` is the SHA-256 of the model.
    #[allow(clippy::too_many_arguments)]
    pub fn background_mask(
        &self,
        source: &Path,
        info: &MediaInfo,
        stream: usize,
        span: ct_media::proxy::Span,
        model: [u8; 32],
        ticket: Option<&RefreshTicket>,
        cancel: &dyn Fn() -> bool,
        progress: impl FnMut(Progress),
        derive: impl FnMut(&mut ct_media::VideoFrame) -> ct_media::proxy::Result<()>,
    ) -> Result<Ready, Failure> {
        self.bundle(
            source,
            info,
            Asset::BackgroundMask {
                stream,
                model,
                start: span.start,
                end: span.end,
            },
            ticket,
            None,
            cancel,
            |video, limits, interrupted| {
                ct_media::proxy::generate_derived_span(
                    source,
                    stream,
                    video,
                    Profile::default(),
                    span,
                    limits,
                    interrupted,
                    progress,
                    derive,
                )
            },
        )
    }

    /// A ready bundle of `asset`: a cached one, or one `generate` writes into the
    /// given video path within the given limits, checking the given cancellation.
    #[allow(clippy::too_many_arguments)]
    fn bundle(
        &self,
        source: &Path,
        info: &MediaInfo,
        asset: Asset,
        ticket: Option<&RefreshTicket>,
        rejected: Option<&Path>,
        cancel: &dyn Fn() -> bool,
        generate: impl FnOnce(
            &Path,
            Limits,
            &dyn Fn() -> bool,
        ) -> Result<ProxyIndex, ct_media::proxy::ProxyError>,
    ) -> Result<Ready, Failure> {
        if cancel() {
            return Err(Failure::Cancelled);
        }
        let (initial_epoch, config) = self.snapshot().ok_or(Failure::Disabled)?;
        {
            let _guard = self.transaction(&config, Stage::Initial)?;
            // Local maintenance can delay this worker. Recheck before admission
            // can prune assets in a directory the request no longer owns.
            if cancel() {
                return Err(Failure::Cancelled);
            }
            if !self.is_current(initial_epoch) || ticket.is_some_and(|ticket| !ticket.is_current())
            {
                return Err(Failure::Stale);
            }
            if !budget::admit(&config, 0, None)? || config.max_bytes <= HEADER_RESERVE + 128 {
                return Err(Failure::Budget);
            }
        }
        let (epoch, config, key) = self
            .prepare_with_policy(
                source,
                asset,
                ticket,
                super::ticket::Policy::Explicit {
                    epoch: initial_epoch,
                    cancel,
                },
            )
            .ok_or_else(|| {
                if cancel() {
                    Failure::Cancelled
                } else if !self.is_current(initial_epoch) {
                    Failure::Stale
                } else {
                    preparation_failure(self, &config, source, ticket, initial_epoch, cancel)
                }
            })?;
        let mut ready = None;
        let (staging, owner, lease) = {
            let _guard = self.transaction(&config, Stage::Reserve)?;
            if cancel() || !current(self, epoch, &config, &key, ticket) {
                return Err(Failure::Stale);
            }
            if !budget::admit(&config, 0, None)? {
                return Err(Failure::Budget);
            }
            let mut bundles = inventory(&config)?;
            if let Some(rejected) = rejected
                && let Some(bundle) = bundles.iter_mut().find(|bundle| {
                    bundle.owner.key == key
                        && bundle.owner.info == *info
                        && bundle.ready
                        && bundle.path.join(VIDEO) == rejected
                })
            {
                // Playback has already rejected this exact immutable bundle.
                // Preserve existing readers and retire only the matched cache key.
                if cancel() || !current(self, epoch, &config, &key, ticket) {
                    return Err(Failure::Stale);
                }
                bundle.retire()?;
                if !bundle.active() {
                    let _ = bundle.remove()?;
                }
            }
            for bundle in bundles {
                if bundle.owner.key == key
                    && bundle.owner.info == *info
                    && bundle.ready
                    && !bundle.retired
                {
                    // Release our temporary exclusive inspection lock before
                    // acquiring the reader lease, still under the budget guard.
                    let path = bundle.path.clone();
                    drop(bundle);
                    if let Ok(value) = load(&path, &key, info) {
                        ready = Some(value);
                        break;
                    }
                }
            }
            if let Some(ready) = ready {
                drop(_guard);
                match ct_media::proxy::ProxyDecoder::open(&ready.path, ready.index.clone()) {
                    Ok(decoder) => drop(decoder),
                    Err(error) => {
                        let failed_path = ready.path.clone();
                        // Native open and destruction finish outside the budget
                        // guard. Release only our own reader before revalidation.
                        drop(ready);
                        #[cfg(test)]
                        self.observe(super::observation::Event::InvalidHit);
                        let _guard = self.transaction(&config, Stage::RetireInvalid)?;
                        if cancel() {
                            return Err(Failure::Cancelled);
                        }
                        if !current(self, epoch, &config, &key, ticket) {
                            return Err(Failure::Stale);
                        }
                        for mut bundle in inventory(&config)? {
                            if bundle.path.join(VIDEO) == failed_path
                                && bundle.owner.key == key
                                && bundle.owner.info == *info
                                && bundle.ready
                            {
                                bundle.retire()?;
                                if !bundle.active() {
                                    let _ = bundle.remove()?;
                                }
                                break;
                            }
                        }
                        // Keep this attempt visibly failed. A later explicit
                        // Generate can create a fresh bundle from the original.
                        return Err(Failure::Generation(error.to_string()));
                    }
                }
                if cancel() || !current(self, epoch, &config, &key, ticket) {
                    return Err(Failure::Stale);
                }
                return Ok(ready);
            }
            let protect = revision::path(&config, &key.source);
            let reserved = budget::reservation_capacity(&config, &protect)?;
            if reserved <= HEADER_RESERVE + 128
                || !budget::admit(&config, reserved, Some(&protect))?
            {
                return Err(Failure::Budget);
            }
            let namespace = namespace(&config);
            fs::create_dir_all(&namespace)?;
            if !storage::plain_directory(&namespace) {
                return Err(Failure::Storage("invalid proxy namespace".into()));
            }
            let temporary = tempfile::Builder::new()
                .prefix("b-")
                .rand_bytes(24)
                .tempdir_in(&namespace)?;
            let id = temporary
                .path()
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .to_owned();
            let lease = create_lease(&temporary.path().join(LEASE))?;
            let owner = Owner {
                version: 1,
                id,
                key,
                info: info.clone(),
                reserved,
            };
            write_new(&temporary.path().join(OWNER), &owner)?;
            (temporary, owner, lease)
        };
        // TempDir is owned by this worker. It cannot escape into the UI result.
        let index_allowance = (owner.reserved / 8).min(ct_media::proxy::MAX_INDEX_BYTES as u64);
        let max_frames = ((index_allowance.saturating_sub(48)) / 8) as usize;
        let video_limit = owner
            .reserved
            .saturating_sub(HEADER_RESERVE + index_allowance);
        let index = generate(
            &staging.path().join(VIDEO),
            Limits {
                max_output_bytes: video_limit,
                max_frames,
            },
            &|| cancel() || !self.is_current(epoch) || ticket.is_some_and(|t| !t.is_current()),
        )
        .map_err(|error| match error {
            ct_media::proxy::ProxyError::Cancelled => Failure::Cancelled,
            ct_media::proxy::ProxyError::FrameLimit | ct_media::proxy::ProxyError::ByteLimit => {
                Failure::Budget
            }
            error => Failure::Generation(error.to_string()),
        })?;
        let bytes = index
            .encode()
            .map_err(|error| Failure::Generation(error.to_string()))?;
        write_bytes(&staging.path().join(INDEX), &bytes)?;
        let manifest = Manifest {
            version: 1,
            id: owner.id.clone(),
            video_bytes: index.video_bytes(),
            index_bytes: bytes.len() as u64,
        };
        let _guard = self.transaction(&config, Stage::Publish)?;
        if cancel() || !current(self, epoch, &config, &owner.key, ticket) {
            return Err(Failure::Stale);
        }
        let published = self.publish_current(epoch, || {
            write_new(&staging.path().join(MANIFEST), &manifest)
        })?;
        if !published {
            return Err(Failure::Stale);
        }
        // Exchanging writer for reader is atomic with respect to cache operations.
        lease.unlock()?;
        lease.try_lock_shared().map_err(budget::lock_error)?;
        let directory = staging.keep();
        Ok(Ready {
            path: directory.join(VIDEO),
            index: Arc::new(index),
            lease: Arc::new(lease),
        })
    }

    /// Immediately retires matching associations on disk; leased bytes are later
    /// reclaimed by worker-only prune, without closing another reader's handle.
    pub fn remove_proxy_videos(
        &self,
        source: &Path,
        info: &MediaInfo,
        ticket: Option<&RefreshTicket>,
        cancel: &dyn Fn() -> bool,
    ) -> Result<(), Failure> {
        let expected_epoch = self.proxy_epoch().ok_or(Failure::Disabled)?;
        for profile in Profile::ALL {
            self.remove_proxy_profile(source, info, profile, ticket, cancel, expected_epoch)?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn remove_proxy_profile(
        &self,
        source: &Path,
        info: &MediaInfo,
        profile: Profile,
        ticket: Option<&RefreshTicket>,
        cancel: &dyn Fn() -> bool,
        expected_epoch: u64,
    ) -> Result<(), Failure> {
        for stream in &info.video {
            if cancel() {
                return Err(Failure::Cancelled);
            }
            let (epoch, config, key) = self
                .prepare(
                    source,
                    Asset::Proxy {
                        stream: stream.index,
                        profile: profile.cache_id(),
                    },
                    ticket,
                )
                .ok_or(Failure::Disabled)?;
            if epoch != expected_epoch || cancel() || !current(self, epoch, &config, &key, ticket) {
                return Err(Failure::Stale);
            }
            let _guard = self.transaction(&config, Stage::Remove)?;
            if epoch != expected_epoch || cancel() || !current(self, epoch, &config, &key, ticket) {
                return Err(Failure::Stale);
            }
            for mut bundle in inventory(&config)? {
                if bundle.owner.key == key && bundle.owner.info == *info {
                    bundle.retire()?;
                    if !bundle.active() {
                        let _ = bundle.remove()?;
                    }
                }
            }
        }
        Ok(())
    }

    pub fn prune_proxies(&self) -> Result<bool, Failure> {
        let (epoch, config) = self.snapshot().ok_or(Failure::Disabled)?;
        let _guard = self.transaction(&config, Stage::Prune)?;
        if !self.is_current(epoch) {
            return Err(Failure::Stale);
        }
        let _ = budget::admit(&config, 0, None)?;
        Ok(inventory(&config)?
            .iter()
            .any(|bundle| bundle.retired && bundle.active()))
    }
}

fn current(
    cache: &MediaCache,
    epoch: u64,
    config: &CacheConfig,
    key: &Key,
    ticket: Option<&RefreshTicket>,
) -> bool {
    let Some(mut actual) = Key::new(&key.source, key.asset.clone()) else {
        return false;
    };
    actual.revision = key.revision.clone();
    cache.is_current(epoch)
        && ticket.is_none_or(RefreshTicket::is_current)
        && actual == *key
        && revision::current(config, &key.source)
            .ok()
            .flatten()
            .as_ref()
            == Some(&key.revision)
}

#[cfg(test)]
mod alpha_tests;
#[cfg(test)]
mod review_tests;

fn preparation_failure(
    cache: &MediaCache,
    config: &CacheConfig,
    source: &Path,
    ticket: Option<&RefreshTicket>,
    epoch: u64,
    cancel: &dyn Fn() -> bool,
) -> Failure {
    let interrupted = || {
        if cancel() {
            Some(Failure::Cancelled)
        } else if !cache.is_current(epoch) || ticket.is_some_and(|ticket| !ticket.is_current()) {
            Some(Failure::Stale)
        } else {
            None
        }
    };
    if let Some(reason) = interrupted() {
        return reason;
    }
    let _guard = match cache.transaction(config, Stage::Preparation) {
        Ok(guard) => guard,
        Err(error) => return interrupted().unwrap_or_else(|| error.into()),
    };
    // Diagnostic waits must not hide a cancellation or a superseding request.
    if let Some(reason) = interrupted() {
        return reason;
    }
    if let Ok(source) = source.canonicalize() {
        match budget::reservation_capacity(config, &revision::path(config, &source)) {
            Ok(bytes) if bytes <= HEADER_RESERVE + 128 => return Failure::Budget,
            Err(error) => return error.into(),
            _ => {}
        }
    }
    Failure::Storage("cache source identity could not be prepared".into())
}
