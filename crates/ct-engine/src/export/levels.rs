//! Synchronous scoped display signals; independent of encoded audio and output fps.
use std::cell::RefCell;
use std::collections::BTreeMap;

use super::*;
use crate::audio_levels::scopes::{
    ContextPool, ExecutionError, ResolvedSource, ScopeLimits, ScopeManifest, ScopedEvaluator,
    SourceKey,
};
use crate::audio_levels::{AudioFrame, LevelError, PayloadMode, VisualRequest, VisualSignals};

/// Projects without audio visualizers retain their original export path.
pub(super) struct Levels(Option<ScopedLevels>);

impl Levels {
    pub fn new(project: &Project) -> Result<Self, ExportError> {
        if !project.uses_audio_levels() && !project.uses_audio_source_bindings() {
            return Ok(Self(None));
        }
        Ok(Self(Some(ScopedLevels::new(project)?)))
    }

    pub fn scene<R>(
        &mut self,
        project: &Project,
        at: Time,
        cancel: &AtomicBool,
        build: impl FnOnce(Option<&AudioFrame<'_>>) -> R,
    ) -> Result<R, ExportError> {
        if cancel.load(Ordering::Relaxed) {
            return Err(ExportError::Cancelled);
        }
        if let Some(scoped) = &mut self.0 {
            scoped.manifest.validate_composition_time(at)?;
            return scoped.scene(project, cancel, |frame| build(Some(frame)));
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(ExportError::Cancelled);
        }
        let result = build(None);
        if cancel.load(Ordering::Relaxed) {
            return Err(ExportError::Cancelled);
        }
        Ok(result)
    }
}

struct ScopedLevels {
    manifest: Arc<ScopeManifest>,
    contexts: ContextPool,
    owners: BTreeMap<SourceKey, ScopedEvaluator>,
    memo: BTreeMap<(SourceKey, u64), VisualSignals>,
    failure: Option<ExportError>,
}

impl ScopedLevels {
    pub fn new(project: &Project) -> Result<Self, ExportError> {
        let manifest = Arc::new(ScopeManifest::new(
            Arc::new(project.clone()),
            ScopeLimits::default(),
        )?);
        Ok(Self {
            contexts: ContextPool::new(manifest.clone()),
            manifest,
            owners: BTreeMap::new(),
            memo: BTreeMap::new(),
            failure: None,
        })
    }

    /// The scene traversal captures original local IDs and outer project time.
    /// Check its explicit error channel before the caller renders or writes pixels.
    pub fn scene<R>(
        &mut self,
        project: &Project,
        cancel: &AtomicBool,
        build: impl FnOnce(&AudioFrame<'_>) -> R,
    ) -> Result<R, ExportError> {
        if cancel.load(Ordering::Relaxed) {
            return Err(ExportError::Cancelled);
        }
        self.memo.clear();
        self.failure = None;
        let manifest = self.manifest.clone();
        let cell = RefCell::new(&mut *self);
        let lookup = |request: VisualRequest<'_>| {
            let mut owner = cell.borrow_mut();
            if owner.failure.is_some() {
                return None;
            }
            let result = request
                .source
                .map_err(ExportError::from)
                .and_then(|source| owner.signal(&source, cancel));
            match result {
                Ok(signal) => Some(signal),
                Err(error) => {
                    owner.failure = Some(error);
                    None
                }
            }
        };
        let frame = AudioFrame::new(&manifest, project, &lookup)
            .ok_or(ExportError::AudioSourceUnavailable)?;
        let result = build(&frame);
        if let Some(error) = cell.borrow_mut().failure.take() {
            return Err(error);
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(ExportError::Cancelled);
        }
        Ok(result)
    }

    fn signal(
        &mut self,
        request: &ResolvedSource<'_>,
        cancel: &AtomicBool,
    ) -> Result<VisualSignals, ExportError> {
        if cancel.load(Ordering::Relaxed) {
            return Err(ExportError::Cancelled);
        }
        let key = request.source().key.clone();
        let address = (key.clone(), request.completed_buckets());
        if let Some(signal) = self.memo.get(&address) {
            return Ok(signal.clone());
        }
        if !self.owners.contains_key(&key) {
            let evaluator = ScopedEvaluator::with_context(
                self.manifest.clone(),
                key.clone(),
                self.contexts.get(&key).map_err(execution_error)?,
            )
            .map_err(execution_error)?;
            self.owners.insert(key.clone(), evaluator);
        }
        let evaluator = self.owners.get_mut(&key).expect("admitted source owner");
        let stopped = || cancel.load(Ordering::Relaxed);
        let signal = match request.source().config.mode {
            PayloadMode::Peaks => VisualSignals::peak(
                evaluator
                    .evaluate(request, stopped)
                    .map_err(execution_error)?,
            ),
            PayloadMode::Waveform => VisualSignals::window(
                &evaluator
                    .evaluate_window(request, stopped)
                    .map_err(execution_error)?,
            ),
            PayloadMode::Spectrum => VisualSignals::spectrum(
                &evaluator
                    .evaluate_spectrum(request, stopped)
                    .map_err(execution_error)?,
            ),
        };
        self.memo.insert(address, signal.clone());
        Ok(signal)
    }
}

fn execution_error(error: ExecutionError) -> ExportError {
    match error {
        ExecutionError::Analysis(error) => error.into(),
        _ => ExportError::AudioSourceUnavailable,
    }
}

impl From<LevelError> for ExportError {
    fn from(error: LevelError) -> Self {
        match error {
            LevelError::Interrupted => Self::Cancelled,
            error => Self::AudioLevels(error),
        }
    }
}
