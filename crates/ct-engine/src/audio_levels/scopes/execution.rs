//! Synchronous observation of one admitted source; this is not a worker registry.

use std::sync::Arc;

use ct_model::Time;

use super::{ResolvedSource, ScopeManifest, SourceKey};
use crate::audio_levels::{
    AnalysisSource, EnvelopeWindow, LevelError, LevelEvaluator, SpectrumSnapshot, StereoEnvelope,
    StereoPeak,
};

mod context;
pub(crate) use context::LocalContext;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ExecutionError {
    #[error("audio source was not admitted: {0:?}")]
    UnadmittedSource(SourceKey),
    #[error("audio request belongs to a different source or manifest")]
    MismatchedRequest,
    #[error(transparent)]
    Analysis(#[from] LevelError),
}

// Canonical access is private to the audio-level implementation. The worker
// creates this capability only for an admitted immutable owner; no inverse
// ancestor clock is needed to advance a frozen or offset local source.
impl crate::audio_levels::worker::Evaluation for ScopedEvaluator {
    fn evaluate(
        &mut self,
        at: Time,
        interrupted: &dyn Fn() -> bool,
    ) -> Result<StereoPeak, LevelError> {
        self.evaluator.evaluate(at, interrupted)
    }
    fn cached(&self, at: Time) -> Option<StereoPeak> {
        self.evaluator.cached(at)
    }
    fn cached_envelope(&self, at: Time) -> Option<StereoEnvelope> {
        self.evaluator.cached_envelope(at)
    }
    fn cached_spectrum_bucket(&self, at: Time) -> Option<crate::audio_levels::SpectrumBucket> {
        self.evaluator.cached_spectrum_bucket(at)
    }
    fn completed_buckets(&self) -> usize {
        self.evaluator.completed_buckets()
    }
}

/// One canonical evaluator, with immutable source and admitted configuration.
///
/// Work and destruction are synchronous; callers must keep them off the UI thread.
/// This constructor alone does not enforce one instance per manifest source, nor
/// a process-wide memory bound. Decoder failures retain logged-silence semantics.
pub struct ScopedEvaluator {
    manifest: Arc<ScopeManifest>,
    source: usize,
    evaluator: LevelEvaluator,
}

impl ScopedEvaluator {
    /// Reject unadmitted sources before constructing a context or native state.
    pub fn new(manifest: Arc<ScopeManifest>, key: SourceKey) -> Result<Self, ExecutionError> {
        let context = LocalContext::new(manifest.clone(), &key)?;
        Self::with_context(manifest, key, &context)
    }

    pub(crate) fn with_context(
        manifest: Arc<ScopeManifest>,
        key: SourceKey,
        context: &LocalContext,
    ) -> Result<Self, ExecutionError> {
        let source = manifest
            .sources
            .binary_search_by(|entry| entry.key.cmp(&key))
            .map_err(|_| ExecutionError::UnadmittedSource(key.clone()))?;
        let project = context.for_source(&manifest, &key)?;
        let analysis = match key {
            SourceKey::Composition => AnalysisSource::Composition,
            SourceKey::LocalTrack { track, .. } => AnalysisSource::RootTrackPreMaster(track),
        };
        let evaluator =
            LevelEvaluator::with_source(project, analysis, manifest.sources[source].config)?;
        Ok(Self {
            manifest,
            source,
            evaluator,
        })
    }

    pub fn evaluate(
        &mut self,
        request: &ResolvedSource<'_>,
        interrupted: impl Fn() -> bool,
    ) -> Result<StereoPeak, ExecutionError> {
        let time = self.check(request)?;
        Ok(self.evaluator.evaluate(time, interrupted)?)
    }

    pub fn evaluate_window(
        &mut self,
        request: &ResolvedSource<'_>,
        interrupted: impl Fn() -> bool,
    ) -> Result<EnvelopeWindow, ExecutionError> {
        let time = self.check(request)?;
        Ok(self.evaluator.evaluate_window(time, interrupted)?)
    }

    pub fn evaluate_spectrum(
        &mut self,
        request: &ResolvedSource<'_>,
        interrupted: impl Fn() -> bool,
    ) -> Result<SpectrumSnapshot, ExecutionError> {
        let time = self.check(request)?;
        Ok(self.evaluator.evaluate_spectrum(time, interrupted)?)
    }

    pub fn cached(
        &self,
        request: &ResolvedSource<'_>,
    ) -> Result<Option<StereoPeak>, ExecutionError> {
        Ok(self.evaluator.cached(self.check(request)?))
    }

    pub fn cached_envelope(
        &self,
        request: &ResolvedSource<'_>,
    ) -> Result<Option<StereoEnvelope>, ExecutionError> {
        Ok(self.evaluator.cached_envelope(self.check(request)?))
    }

    pub fn cached_window(
        &self,
        request: &ResolvedSource<'_>,
    ) -> Result<Option<EnvelopeWindow>, ExecutionError> {
        Ok(self.evaluator.cached_window(self.check(request)?))
    }

    pub fn cached_spectrum(
        &self,
        request: &ResolvedSource<'_>,
    ) -> Result<Option<SpectrumSnapshot>, ExecutionError> {
        Ok(self.evaluator.cached_spectrum(self.check(request)?))
    }

    pub fn completed_buckets(&self) -> usize {
        self.evaluator.completed_buckets()
    }

    pub fn is_interrupted(&self) -> bool {
        self.evaluator.is_interrupted()
    }

    fn check(&self, request: &ResolvedSource<'_>) -> Result<Time, ExecutionError> {
        if !std::ptr::eq(request.owner, self.manifest.as_ref())
            || request.source.key != self.manifest.sources[self.source].key
        {
            return Err(ExecutionError::MismatchedRequest);
        }
        Ok(request.time)
    }
}
