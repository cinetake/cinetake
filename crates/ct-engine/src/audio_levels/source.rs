//! Immutable runtime source identity; no saved or scoped visualizer binding.

use std::sync::Arc;

use ct_model::{Project, Time, TrackId};

use super::{LevelError, SAMPLE_RATE};
use crate::{
    audio_analysis::AudioAnalysis,
    mixer::{OfflineMixer, TrackBusError, TrackBusMixer},
};

/// A root track is identified within the accompanying immutable project only.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum AnalysisSource {
    #[default]
    Composition,
    /// After track gain and ducking; before master limiting and generated clicks.
    RootTrackPreMaster(TrackId),
}

impl AnalysisSource {
    pub(super) fn validate(self, project: &Project) -> Result<(), LevelError> {
        if let Self::RootTrackPreMaster(track) = self
            && project.timeline.track_index(track).is_none()
        {
            return Err(LevelError::Source(TrackBusError::MissingTrack));
        }
        Ok(())
    }
}

pub(super) enum SourceMixer {
    Composition(OfflineMixer),
    Track(TrackBusMixer),
}

impl SourceMixer {
    pub(super) fn new(project: Arc<Project>, source: AnalysisSource) -> Result<Self, LevelError> {
        source.validate(&project)?;
        match source {
            AnalysisSource::Composition => Ok(Self::Composition(
                OfflineMixer::new(project, SAMPLE_RATE).with_analysis(AudioAnalysis::new()),
            )),
            AnalysisSource::RootTrackPreMaster(track) => {
                TrackBusMixer::new(project, SAMPLE_RATE, track)
                    .map(Self::Track)
                    .map_err(map_track_error)
            }
        }
    }

    pub(super) fn render_interruptible(
        &mut self,
        position: Time,
        output: &mut [f32],
        stop: &dyn Fn() -> bool,
    ) -> Result<(), LevelError> {
        match self {
            Self::Composition(mixer) => mixer
                .render_interruptible(position, output, stop)
                .map_err(|_| LevelError::Interrupted),
            Self::Track(mixer) => {
                let frame = u64::try_from(position.to_samples(SAMPLE_RATE))
                    .map_err(|_| LevelError::Source(TrackBusError::PositionOverflow))?;
                mixer
                    .render_interruptible(frame, output, stop)
                    .map_err(map_track_error)
            }
        }
    }
}

fn map_track_error(error: TrackBusError) -> LevelError {
    match error {
        TrackBusError::Interrupted => LevelError::Interrupted,
        TrackBusError::Allocation => LevelError::Allocation,
        error => LevelError::Source(error),
    }
}

#[cfg(test)]
mod tests;
