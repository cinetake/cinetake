//! Immutable source demand, synchronous analysis and a bounded asynchronous owner.
//! Manifest construction itself creates no native audio owner.

use std::sync::Arc;

use ct_model::{ClipId, ClipSource, Project, Time, TrackId, annotation::AudioVisualizerSource};

use super::{AnalysisConfig, MAX_CACHE_BYTES};

mod budget;
mod clock;
mod collect;
mod compat;
mod contexts;
mod execution;
mod worker;

pub use compat::compatible;
pub(crate) use contexts::ContextPool;
pub use execution::{ExecutionError, ScopedEvaluator};
pub use worker::{ScopedLookup, ScopedWorker, ScopedWorkerError};

/// Internal admission ceiling, not a promise of history length or native memory use.
pub const MAX_SOURCES: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum SourceKey {
    Composition,
    LocalTrack { scope: Vec<ClipId>, track: TrackId },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceDemand {
    pub key: SourceKey,
    pub config: AnalysisConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScopeLimits {
    pub max_sources: usize,
    pub evaluator_bytes: usize,
    pub mirror_bytes: usize,
}

impl Default for ScopeLimits {
    fn default() -> Self {
        Self {
            max_sources: MAX_SOURCES,
            evaluator_bytes: MAX_CACHE_BYTES,
            mirror_bytes: MAX_CACHE_BYTES,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ScopeError {
    #[error("invalid aggregate audio analysis limits")]
    InvalidLimits,
    #[error("audio analysis needs {requested} sources, exceeding {limit}")]
    SourceLimit { requested: usize, limit: usize },
    #[error("audio source nesting exceeds the supported limit")]
    NestingLimit,
    #[error("ambiguous local clip {0:?}")]
    AmbiguousClip(ClipId),
    #[error("missing local clip {0:?}")]
    MissingClip(ClipId),
    #[error("source path clip {0:?} is not a group")]
    NotGroup(ClipId),
    #[error("clip {0:?} is not an audio visualizer")]
    NotVisualizer(ClipId),
    #[error("missing local audio track {0:?}")]
    MissingTrack(TrackId),
    #[error("ambiguous local audio track {0:?}")]
    AmbiguousTrack(TrackId),
    #[error("invalid source timing for group {0:?}")]
    InvalidClock(ClipId),
    #[error("audio source clock is outside the representable range")]
    ClockOverflow,
    #[error("audio source request needs {requested} buckets, exceeding {limit}")]
    BudgetExceeded { requested: u64, limit: usize },
    #[error("audio source was not admitted by this manifest")]
    SourceUnavailable,
}

/// Declared sources, including hidden/out-of-range annotations. This is not a
/// visibility list. Build a new candidate before replacing an accepted manifest.
#[derive(Debug)]
pub struct ScopeManifest {
    project: Arc<Project>,
    sources: Vec<SourceDemand>,
}

/// A result borrows its immutable owner, keeping source identity and project paired.
#[derive(Debug)]
pub enum ScopedRequest<'a> {
    Unbound,
    Source(ResolvedSource<'a>),
}

#[derive(Debug)]
pub struct ResolvedSource<'a> {
    owner: &'a ScopeManifest,
    source: &'a SourceDemand,
    time: Time,
    completed_buckets: u64,
}

impl ResolvedSource<'_> {
    pub fn project(&self) -> &Arc<Project> {
        &self.owner.project
    }
    pub fn source(&self) -> &SourceDemand {
        self.source
    }
    pub fn time(&self) -> Time {
        self.time
    }
    pub fn completed_buckets(&self) -> u64 {
        self.completed_buckets
    }
}

impl ScopeManifest {
    /// Validates source identities and group clocks, not unrelated project effects.
    /// Admission precedes all evaluator, FFT, decoder and mirror construction.
    pub fn new(project: Arc<Project>, limits: ScopeLimits) -> Result<Self, ScopeError> {
        limits.validate()?;
        let declared = collect::declared(&project, limits.max_sources)?;
        let sources = budget::admit(declared, limits)?;
        Ok(Self { project, sources })
    }

    pub fn project(&self) -> &Arc<Project> {
        &self.project
    }
    /// Unique demands in ascending SourceKey order, with strongest modes admitted.
    pub fn sources(&self) -> &[SourceDemand] {
        &self.sources
    }
    /// Admitted payload capacity for each of evaluator and mirror, not their sum.
    /// No history has been allocated by this manifest.
    pub fn retained_bytes(&self) -> usize {
        self.sources
            .iter()
            .map(|source| source.config.max_buckets * source.config.mode.bucket_bytes())
            .sum()
    }

    /// Preserve the enclosing Composition export horizon even on a blank frame.
    /// Local buses instead validate only the actual mapped times they consume.
    pub(crate) fn validate_composition_time(&self, at: Time) -> Result<(), super::LevelError> {
        if let Some(source) = self
            .sources
            .iter()
            .find(|source| source.key == SourceKey::Composition)
        {
            let requested = super::cache::bucket_count(at);
            if requested > source.config.max_buckets as u64 {
                return Err(super::LevelError::CacheLimit {
                    requested,
                    limit: source.config.max_buckets,
                });
            }
        }
        Ok(())
    }

    pub fn request(
        &self,
        scope: &[ClipId],
        annotation: ClipId,
        outer: Time,
    ) -> Result<ScopedRequest<'_>, ScopeError> {
        let (timeline, parents) = clock::owner(&self.project, scope)?;
        let clip = timeline
            .clip(annotation)
            .ok_or(ScopeError::MissingClip(annotation))?;
        let ClipSource::Annotation(value) = &clip.source else {
            return Err(ScopeError::NotVisualizer(annotation));
        };
        if !value.is_audio_visualizer() {
            return Err(ScopeError::NotVisualizer(annotation));
        }
        let (key, time) = match value.audio_source {
            AudioVisualizerSource::Unbound => return Ok(ScopedRequest::Unbound),
            AudioVisualizerSource::Composition => (SourceKey::Composition, outer),
            AudioVisualizerSource::TrackPreMaster(track) => {
                let mut time = outer;
                for parent in parents {
                    time = clock::at(&self.project, parent, time)?;
                }
                (
                    SourceKey::LocalTrack {
                        scope: scope.to_vec(),
                        track,
                    },
                    time,
                )
            }
        };
        let index = self
            .sources
            .binary_search_by(|source| source.key.cmp(&key))
            .map_err(|_| ScopeError::SourceUnavailable)?;
        let source = &self.sources[index];
        let completed_buckets = super::cache::bucket_count(time);
        if completed_buckets > source.config.max_buckets as u64 {
            return Err(ScopeError::BudgetExceeded {
                requested: completed_buckets,
                limit: source.config.max_buckets,
            });
        }
        Ok(ScopedRequest::Source(ResolvedSource {
            owner: self,
            source,
            time,
            completed_buckets,
        }))
    }
}
