use super::*;
use crate::audio_levels::{
    FIRST_SPECTRUM_BUCKET, LevelError, PayloadMode, StereoEnvelope, WINDOW_BUCKETS,
};
use shared::State;

fn read<T>(
    shared: &Shared,
    request: &ResolvedSource<'_>,
    observe: impl FnOnce(&State, usize, usize) -> Result<Option<T>, LevelError>,
) -> ScopedLookup<T> {
    let state = match shared.state.try_lock() {
        Ok(state) => state,
        Err(std::sync::TryLockError::Poisoned(error)) => error.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return ScopedLookup::Pending,
    };
    let index = match state.generation.index(request) {
        Ok(index) => index,
        Err(error) => return ScopedLookup::Failed(error),
    };
    if shared.stopped.load(Ordering::Acquire) {
        return ScopedLookup::Failed(WorkerError::Stopped.into());
    }
    match observe(&state, index, request.completed_buckets as usize) {
        Ok(Some(value)) => return ScopedLookup::Ready(value),
        Err(error) => return ScopedLookup::Failed(ExecutionError::Analysis(error).into()),
        Ok(None) => {}
    }
    if let Some(error) = state.failures[index].as_ref().or(state.failure.as_ref()) {
        return ScopedLookup::Failed(error.clone());
    }
    if shared.ended.load(Ordering::Acquire) {
        return ScopedLookup::Failed(WorkerError::WorkerFailed.into());
    }
    ScopedLookup::Pending
}

pub(super) fn peak(shared: &Shared, request: &ResolvedSource<'_>) -> ScopedLookup<StereoPeak> {
    read(shared, request, |state, index, count| {
        Ok(if count == 0 {
            Some(StereoPeak::default())
        } else {
            state.views[index]
                .as_ref()
                .and_then(|view| view.get(count - 1))
        })
    })
}

pub(super) fn window(
    shared: &Shared,
    request: &ResolvedSource<'_>,
) -> ScopedLookup<EnvelopeWindow> {
    let mut output = [StereoEnvelope::default(); WINDOW_BUCKETS];
    read(shared, request, |state, index, count| {
        if !state.generation.manifest.sources[index]
            .config
            .mode
            .supports_waveform()
        {
            return Err(LevelError::WaveformUnavailable);
        }
        Ok((count == 0
            || state.views[index]
                .as_ref()
                .is_some_and(|view| view.window(count, &mut output)))
        .then_some(output))
    })
}

pub(super) fn spectrum(
    shared: &Shared,
    request: &ResolvedSource<'_>,
) -> ScopedLookup<SpectrumSnapshot> {
    let mut output = [StereoEnvelope::default(); WINDOW_BUCKETS];
    read(shared, request, |state, index, count| {
        if state.generation.manifest.sources[index].config.mode != PayloadMode::Spectrum {
            return Err(LevelError::SpectrumUnavailable);
        }
        if count == 0 {
            return Ok(Some(SpectrumSnapshot {
                window: output,
                bands: None,
            }));
        }
        Ok(state.views[index].as_ref().and_then(|view| {
            if !view.window(count, &mut output) {
                return None;
            }
            view.spectrum(count - 1).map(|bands| SpectrumSnapshot {
                window: output,
                bands: (count >= FIRST_SPECTRUM_BUCKET).then_some(bands),
            })
        }))
    })
}
