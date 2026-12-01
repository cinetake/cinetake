//! Constant-work raw visualizer source/bands; no local TrackId resolution or DSP.
use super::{AnnotationAudioSource, RawAnnotationAudio, U64};
use ct_model::{Clip, ClipSource, annotation::AudioVisualizerSource};

pub(super) fn inspect(clip: &Clip) -> RawAnnotationAudio {
    let ClipSource::Annotation(annotation) = &clip.source else {
        return RawAnnotationAudio::None {};
    };
    if !annotation.is_audio_visualizer() {
        return RawAnnotationAudio::None {};
    }
    RawAnnotationAudio::Stored {
        source: match annotation.audio_source {
            AudioVisualizerSource::Composition => AnnotationAudioSource::Composition {},
            AudioVisualizerSource::Unbound => AnnotationAudioSource::Unbound {},
            AudioVisualizerSource::TrackPreMaster(track) => AnnotationAudioSource::Track {
                track: U64(track.0),
            },
        },
        bands: annotation.spectrum_bands.into(),
    }
}

#[cfg(test)]
#[path = "annotation_audio/tests.rs"]
mod tests;
