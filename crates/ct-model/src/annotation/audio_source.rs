//! Local audio references. A TrackId belongs to the containing timeline only.

use serde::{Deserialize, Serialize};

use super::{Annotation, AnnotationKind};
use crate::{Clip, ClipSource, Project, Timeline, TrackId};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioVisualizerSource {
    /// Retains the existing composition/render-owner signal, including clicks.
    #[default]
    Composition,
    /// Local track after gain and ducking, before master limiting/generated clicks.
    TrackPreMaster(TrackId),
    /// An edit could not preserve the target's local identity; never a silent bus.
    Unbound,
}

impl AudioVisualizerSource {
    pub fn is_composition(&self) -> bool {
        matches!(self, Self::Composition)
    }
}

impl Annotation {
    pub fn is_audio_visualizer(&self) -> bool {
        matches!(
            self.kind,
            AnnotationKind::AudioLevelBars
                | AnnotationKind::AudioWaveform
                | AnnotationKind::AudioSpectrum
        )
    }
}

impl Clip {
    /// Remap only this clip's local reference. A group owns a separate namespace.
    pub fn remap_audio_source(&mut self, resolve: impl Fn(TrackId) -> Option<TrackId>) {
        if let ClipSource::Annotation(annotation) = &mut self.source
            && let AudioVisualizerSource::TrackPreMaster(track) = annotation.audio_source
        {
            annotation.audio_source = resolve(track)
                .map(AudioVisualizerSource::TrackPreMaster)
                .unwrap_or(AudioVisualizerSource::Unbound);
        }
    }
}

impl Timeline {
    pub(crate) fn references_audio_track(&self, target: TrackId) -> bool {
        self.tracks
            .iter()
            .flat_map(|track| &track.clips)
            .any(|clip| {
                matches!(&clip.source, ClipSource::Annotation(annotation)
                if annotation.audio_source == AudioVisualizerSource::TrackPreMaster(target))
            })
    }

    pub(crate) fn validate_local_audio_sources(&self) -> Result<(), String> {
        let mut counts = std::collections::HashMap::new();
        for track in &self.tracks {
            *counts.entry(track.id).or_insert(0usize) += 1;
        }
        for clip in self.tracks.iter().flat_map(|track| &track.clips) {
            let ClipSource::Annotation(annotation) = &clip.source else {
                continue;
            };
            if annotation.audio_source.is_composition() {
                continue;
            }
            if !annotation.is_audio_visualizer() {
                return Err("only audio visualizers can select an audio source".into());
            }
            if let AudioVisualizerSource::TrackPreMaster(track) = annotation.audio_source
                && counts.get(&track) != Some(&1)
            {
                return Err("audio visualizer source must identify exactly one local track".into());
            }
        }
        Ok(())
    }

    pub(crate) fn validate_audio_sources(&self) -> Result<(), String> {
        fn visit(timeline: &Timeline, depth: usize) -> Result<(), String> {
            if depth > crate::timeline::MAX_GROUP_DEPTH {
                return Err("audio source group nesting exceeds the supported depth".into());
            }
            timeline.validate_local_audio_sources()?;
            for clip in timeline.tracks.iter().flat_map(|track| &track.clips) {
                if let ClipSource::Group(group) = &clip.source {
                    visit(&group.timeline, depth + 1)?;
                }
            }
            Ok(())
        }
        visit(self, 0)
    }

    pub fn uses_audio_source_bindings(&self) -> bool {
        self.clips_recursive().into_iter().any(|clip| {
            matches!(&clip.source, ClipSource::Annotation(annotation) if !annotation.audio_source.is_composition())
        })
    }
}

impl Project {
    pub fn uses_audio_source_bindings(&self) -> bool {
        self.timeline.uses_audio_source_bindings()
    }
}
