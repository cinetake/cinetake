//! Existing local visualizer routing/band fields only; never probe or open audio.
use super::super::protocol::{AnnotationAudioSource, valid_annotation_spectrum_bands};
use ct_model::{
    ClipId, ClipSource, EditError, Timeline, TrackId,
    annotation::{AnnotationKind, AudioVisualizerSource, SpectrumBandCount},
};

fn target(
    timeline: &Timeline,
    id: ClipId,
    spectrum_only: bool,
) -> ct_model::EditResult<(usize, usize)> {
    let mut matching = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
    });
    let (track, index) = matching.next().ok_or(EditError::NotFound)?;
    if matching.next().is_some() {
        return Err(EditError::UnsupportedGroup(
            "automation annotation identity is ambiguous".into(),
        ));
    }
    let row = &timeline.tracks[track];
    if row.locked {
        return Err(EditError::Locked);
    }
    let ClipSource::Annotation(annotation) = &row.clips[index].source else {
        return Err(unsupported());
    };
    if !annotation.is_audio_visualizer()
        || spectrum_only && annotation.kind != AnnotationKind::AudioSpectrum
    {
        return Err(unsupported());
    }
    Ok((track, index))
}
fn unsupported() -> EditError {
    EditError::UnsupportedGroup(
        "audio routing requires a visualizer; band count requires AudioSpectrum".into(),
    )
}
pub(super) fn set_source(
    timeline: &mut Timeline,
    id: ClipId,
    source: &AnnotationAudioSource,
) -> ct_model::EditResult<()> {
    let (track, index) = target(timeline, id, false)?;
    let source = match source {
        AnnotationAudioSource::Composition {} => AudioVisualizerSource::Composition,
        AnnotationAudioSource::Unbound {} => AudioVisualizerSource::Unbound,
        AnnotationAudioSource::Track { track } => {
            let id = TrackId(track.0);
            let mut matching = timeline.tracks.iter().filter(|row| row.id == id);
            let _ = matching.next().ok_or(EditError::NotFound)?;
            if matching.next().is_some() {
                return Err(EditError::UnsupportedGroup(
                    "visualizer source must identify exactly one local saved track".into(),
                ));
            }
            // Source mute/hidden/lock flags are read-routing metadata, never a permission to edit that track.
            AudioVisualizerSource::TrackPreMaster(id)
        }
    };
    let ClipSource::Annotation(annotation) = &mut timeline.tracks[track].clips[index].source else {
        return Err(unsupported());
    };
    if annotation.audio_source != source {
        annotation.audio_source = source;
    }
    Ok(())
}
pub(super) fn set_bands(
    timeline: &mut Timeline,
    id: ClipId,
    bands: u8,
) -> ct_model::EditResult<()> {
    if !valid_annotation_spectrum_bands(bands) {
        return Err(EditError::InvalidTime);
    }
    let bands = SpectrumBandCount::try_from(bands).map_err(|_| EditError::InvalidTime)?;
    let (track, index) = target(timeline, id, true)?;
    let ClipSource::Annotation(annotation) = &mut timeline.tracks[track].clips[index].source else {
        return Err(unsupported());
    };
    if annotation.spectrum_bands != bands {
        annotation.spectrum_bands = bands;
    }
    Ok(())
}

#[cfg(test)]
#[path = "annotation_audio_source/tests.rs"]
mod tests;
