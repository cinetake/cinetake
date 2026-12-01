//! Runtime-only preview video representations. Original project media stays authoritative.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ct_media::proxy::ProxyIndex;
use ct_model::MediaInfo;

pub(crate) mod decode;
pub(crate) mod stills;

/// Invalid metadata binding; construction never opens media or performs I/O.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PreviewSourceError {
    #[error("the original video stream is missing")]
    MissingStream,
    #[error("the proxy index does not describe the selected original stream")]
    MismatchedIndex,
    #[error("more than one proxy describes the same original source")]
    DuplicateSource,
    #[error("the proxy does not describe this player's original source")]
    MismatchedSource,
}

struct Binding {
    original_path: PathBuf,
    original_info: MediaInfo,
    original_stream: usize,
    proxy_path: PathBuf,
    index: Arc<ProxyIndex>,
    // A cache lease may close an OS handle on Drop, but must not do cleanup I/O.
    _lease: Arc<dyn Send + Sync>,
}

/// One validated original-source binding and immutable proxy/lease identity.
/// Clone this descriptor for the same selection. Construct a new descriptor for
/// explicit retry; repeated snapshots do not retry a failed representation.
#[derive(Clone)]
pub struct PreviewProxy(Arc<Binding>);

impl std::fmt::Debug for PreviewProxy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreviewProxy")
            .field("original_path", &self.0.original_path)
            .field("original_stream", &self.0.original_stream)
            .field("proxy_path", &self.0.proxy_path)
            .finish_non_exhaustive()
    }
}

impl PartialEq for PreviewProxy {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for PreviewProxy {}

impl PreviewProxy {
    pub fn new(
        original_path: PathBuf,
        original_info: MediaInfo,
        original_stream: usize,
        proxy_path: PathBuf,
        index: Arc<ProxyIndex>,
        lease: Arc<dyn Send + Sync>,
    ) -> Result<Self, PreviewSourceError> {
        let video = original_info
            .video_stream(original_stream)
            .filter(|_| !original_info.is_still_image)
            .ok_or(PreviewSourceError::MissingStream)?;
        if index.original_stream_index() != original_stream
            || index.source_size() != (video.width, video.height)
        {
            return Err(PreviewSourceError::MismatchedIndex);
        }
        Ok(Self(Arc::new(Binding {
            original_path,
            original_info,
            original_stream,
            proxy_path,
            index,
            _lease: lease,
        })))
    }

    pub fn original_path(&self) -> &Path {
        &self.0.original_path
    }
    pub fn original_info(&self) -> &MediaInfo {
        &self.0.original_info
    }
    pub fn original_stream(&self) -> usize {
        self.0.original_stream
    }
    pub(crate) fn proxy_path(&self) -> &Path {
        &self.0.proxy_path
    }
    pub(crate) fn index(&self) -> Arc<ProxyIndex> {
        self.0.index.clone()
    }

    pub(crate) fn matches(&self, path: &Path, info: &MediaInfo, stream: Option<usize>) -> bool {
        self.0.original_path == path
            && self.0.original_info == *info
            && stream == Some(self.0.original_stream)
    }

    pub(crate) fn event(&self, reason: PreviewFailure) -> PreviewEvent {
        PreviewEvent::ProxyFallback {
            source: self.clone(),
            original_path: self.0.original_path.clone(),
            original_stream: self.0.original_stream,
            reason,
        }
    }
}

/// An immutable set of explicitly enabled proxy bindings. Empty means originals.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PreviewSources(Arc<[PreviewProxy]>);

impl PreviewSources {
    pub fn new(sources: Vec<PreviewProxy>) -> Result<Self, PreviewSourceError> {
        for (index, source) in sources.iter().enumerate() {
            if sources[..index].iter().any(|previous| {
                previous.matches(
                    source.original_path(),
                    source.original_info(),
                    Some(source.original_stream()),
                )
            }) {
                return Err(PreviewSourceError::DuplicateSource);
            }
        }
        Ok(Self(sources.into()))
    }

    pub(crate) fn resolve(
        &self,
        path: &Path,
        info: &MediaInfo,
        stream: Option<usize>,
    ) -> Option<PreviewProxy> {
        self.0
            .iter()
            .find(|source| source.matches(path, info, stream))
            .cloned()
    }

    pub(crate) fn contains(&self, source: &PreviewProxy) -> bool {
        self.0.contains(source)
    }
}

/// The whole video representation failed; the owner reopens original video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewFailure {
    Open(String),
    Decode(String),
    Freeze(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewEvent {
    ProxyFallback {
        /// The exact descriptor that failed; compare identity before disabling a
        /// current selection after an explicit same-metadata source refresh.
        source: PreviewProxy,
        original_path: PathBuf,
        original_stream: usize,
        reason: PreviewFailure,
    },
}
