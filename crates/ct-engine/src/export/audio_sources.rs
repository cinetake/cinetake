//! Validate all declared visual sources before creating export staging files.
use super::ExportError;
use crate::audio_levels::scopes::{ScopeLimits, ScopeManifest};
use ct_model::{ClipSource, Project, Timeline, annotation::AudioVisualizerSource};
use std::sync::Arc;

/// Preflight for visual exports, including image export and caller-owned staging.
/// Audio-only export does not render visualizers and intentionally skips this check.
pub fn validate_visual_audio_sources(project: &Project) -> Result<(), ExportError> {
    if !project.uses_audio_levels() && !project.uses_audio_source_bindings() {
        return Ok(());
    }

    // Admission also rejects ambiguous identities, invalid clocks and unsupported
    // aggregate payload demands, including declarations outside the export range.
    ScopeManifest::new(Arc::new(project.clone()), ScopeLimits::default())?;
    if has_unbound(&project.timeline) {
        return Err(ExportError::AudioSourceUnavailable);
    }
    Ok(())
}

fn has_unbound(timeline: &Timeline) -> bool {
    timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .any(|clip| match &clip.source {
            ClipSource::Annotation(annotation) => {
                annotation.audio_source == AudioVisualizerSource::Unbound
            }
            ClipSource::Group(group) => has_unbound(&group.timeline),
            _ => false,
        })
}
