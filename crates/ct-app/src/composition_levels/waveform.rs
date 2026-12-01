//! Exactly one typed observation supplies every projection for a source/count.
use super::*;
use ct_engine::audio_levels::VisualSignals;
use ct_engine::audio_levels::scopes::{
    ExecutionError, ResolvedSource, ScopedLookup, ScopedWorkerError,
};

pub(super) fn configuration(project: &Project) -> AnalysisConfig {
    let mode = if project.uses_audio_spectrum() {
        PayloadMode::Spectrum
    } else if project.uses_audio_waveform() {
        PayloadMode::Waveform
    } else {
        PayloadMode::Peaks
    };
    AnalysisConfig {
        mode,
        max_buckets: mode.max_buckets(),
    }
}

pub(super) fn lookup(worker: Option<&ScopedWorker>, source: &ResolvedSource<'_>) -> Status {
    let Some(worker) = worker else {
        return Status::Pending;
    };
    let mode = source.source().config.mode;
    let result = match mode {
        PayloadMode::Peaks => map(worker.lookup(source), VisualSignals::peak),
        PayloadMode::Waveform => map(worker.lookup_window(source), |value| {
            VisualSignals::window(&value)
        }),
        PayloadMode::Spectrum => map(worker.lookup_spectrum(source), |value| {
            VisualSignals::spectrum(&value)
        }),
    };
    match result {
        ScopedLookup::Ready(signals) => match mode {
            PayloadMode::Peaks => Status::Ready(signals.levels),
            PayloadMode::Waveform => Status::ReadyWaveform {
                levels: signals.levels,
                window: signals.waveform.expect("window projection"),
            },
            PayloadMode::Spectrum => Status::ReadySpectrum {
                levels: signals.levels,
                window: signals.waveform.expect("spectrum window"),
                spectrum: signals.spectrum,
            },
        },
        ScopedLookup::Pending => Status::Pending,
        ScopedLookup::Failed(value) => error(value),
    }
}

fn map<T>(
    lookup: ScopedLookup<T>,
    project: impl FnOnce(T) -> VisualSignals,
) -> ScopedLookup<VisualSignals> {
    match lookup {
        ScopedLookup::Ready(value) => ScopedLookup::Ready(project(value)),
        ScopedLookup::Pending => ScopedLookup::Pending,
        ScopedLookup::Failed(error) => ScopedLookup::Failed(error),
    }
}

pub(super) fn error(error: ScopedWorkerError) -> Status {
    match error {
        ScopedWorkerError::Worker(error) => Status::Failed(error),
        ScopedWorkerError::Execution(ExecutionError::Analysis(error)) => {
            Status::Failed(WorkerError::Level(error))
        }
        ScopedWorkerError::MismatchedRequest
        | ScopedWorkerError::Execution(ExecutionError::MismatchedRequest) => Status::Stale,
        ScopedWorkerError::Execution(ExecutionError::UnadmittedSource(_)) => {
            Status::Unavailable(ScopeError::SourceUnavailable)
        }
    }
}
