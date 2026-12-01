//! Declared demands use local identity; traversal never filters the audible tracks.

use std::collections::{BTreeMap, HashSet};

use ct_model::{
    ClipId, ClipSource, Project, Timeline, TrackId,
    annotation::{AnnotationKind, AudioVisualizerSource},
    timeline::MAX_GROUP_DEPTH,
};

use super::{ScopeError, SourceKey, clock};
use crate::audio_levels::PayloadMode;

pub(super) fn declared(
    project: &Project,
    limit: usize,
) -> Result<BTreeMap<SourceKey, PayloadMode>, ScopeError> {
    let mut sources = BTreeMap::new();
    visit(
        project,
        &project.timeline,
        &mut Vec::new(),
        limit,
        &mut sources,
    )?;
    Ok(sources)
}

fn visit(
    project: &Project,
    timeline: &Timeline,
    path: &mut Vec<ClipId>,
    limit: usize,
    sources: &mut BTreeMap<SourceKey, PayloadMode>,
) -> Result<(), ScopeError> {
    if path.len() > MAX_GROUP_DEPTH {
        return Err(ScopeError::NestingLimit);
    }
    let mut ids = HashSet::new();
    for clip in timeline.tracks.iter().flat_map(|track| &track.clips) {
        if !ids.insert(clip.id) {
            return Err(ScopeError::AmbiguousClip(clip.id));
        }
        match &clip.source {
            ClipSource::Group(group) => {
                clock::map(project, clip)?;
                path.push(clip.id);
                visit(project, &group.timeline, path, limit, sources)?;
                path.pop();
            }
            ClipSource::Annotation(annotation) => {
                let mode = match annotation.kind {
                    AnnotationKind::AudioLevelBars => PayloadMode::Peaks,
                    AnnotationKind::AudioWaveform => PayloadMode::Waveform,
                    AnnotationKind::AudioSpectrum => PayloadMode::Spectrum,
                    _ if annotation.audio_source.is_composition() => continue,
                    _ => return Err(ScopeError::NotVisualizer(clip.id)),
                };
                let key = match annotation.audio_source {
                    AudioVisualizerSource::Unbound => continue,
                    AudioVisualizerSource::Composition => SourceKey::Composition,
                    AudioVisualizerSource::TrackPreMaster(track) => {
                        track_exists(timeline, track)?;
                        SourceKey::LocalTrack {
                            scope: path.clone(),
                            track,
                        }
                    }
                };
                if let Some(previous) = sources.get_mut(&key) {
                    *previous = strongest(*previous, mode);
                } else {
                    if sources.len() >= limit {
                        return Err(ScopeError::SourceLimit {
                            requested: sources.len() + 1,
                            limit,
                        });
                    }
                    sources.insert(key, mode);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn track_exists(timeline: &Timeline, id: TrackId) -> Result<(), ScopeError> {
    match timeline
        .tracks
        .iter()
        .filter(|track| track.id == id)
        .count()
    {
        0 => Err(ScopeError::MissingTrack(id)),
        1 => Ok(()),
        _ => Err(ScopeError::AmbiguousTrack(id)),
    }
}

fn strongest(a: PayloadMode, b: PayloadMode) -> PayloadMode {
    match (a, b) {
        (PayloadMode::Spectrum, _) | (_, PayloadMode::Spectrum) => PayloadMode::Spectrum,
        (PayloadMode::Waveform, _) | (_, PayloadMode::Waveform) => PayloadMode::Waveform,
        _ => PayloadMode::Peaks,
    }
}
