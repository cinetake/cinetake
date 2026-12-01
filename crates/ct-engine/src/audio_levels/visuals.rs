//! Shared display projections and a validated frame-local audio request adapter.
use std::sync::Arc;

use ct_model::{ClipId, Project, Time};

use super::scopes::{ResolvedSource, ScopeError, ScopeManifest, ScopedRequest};
use super::{EnvelopeWindow, SpectrumSnapshot, StereoPeak, render_spectrum, render_window};

#[derive(Debug, Clone, PartialEq)]
pub struct VisualSignals {
    pub levels: [f32; 2],
    pub waveform: Option<Arc<ct_draw::WaveformWindow>>,
    pub spectrum: Option<Arc<ct_draw::SpectrumDisplay>>,
}

impl VisualSignals {
    pub fn peak(StereoPeak(levels): StereoPeak) -> Self {
        Self {
            levels,
            waveform: None,
            spectrum: None,
        }
    }
    pub fn window(window: &EnvelopeWindow) -> Self {
        Self {
            levels: window.last().unwrap().peak().0,
            waveform: Some(Arc::new(render_window(window))),
            spectrum: None,
        }
    }
    pub fn spectrum(snapshot: &SpectrumSnapshot) -> Self {
        Self {
            spectrum: snapshot
                .bands
                .as_ref()
                .map(|bands| Arc::new(render_spectrum(bands))),
            ..Self::window(&snapshot.window)
        }
    }
}

/// A transient request. Consumers retain owned addresses, never these borrows.
pub struct VisualRequest<'a> {
    pub path: &'a [ClipId],
    pub clip: ClipId,
    pub outer: Time,
    pub source: Result<ResolvedSource<'a>, ScopeError>,
}

/// A scene borrows this adapter; the actual raster project stays distinct from
/// the accepted immutable audio snapshot so compatible style edits remain live.
pub struct AudioFrame<'a> {
    manifest: &'a ScopeManifest,
    project: &'a Project,
    lookup: &'a dyn Fn(VisualRequest<'_>) -> Option<VisualSignals>,
}

impl std::fmt::Debug for AudioFrame<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AudioFrame").finish_non_exhaustive()
    }
}

impl<'a> AudioFrame<'a> {
    pub fn new(
        manifest: &'a ScopeManifest,
        project: &'a Project,
        lookup: &'a dyn Fn(VisualRequest<'_>) -> Option<VisualSignals>,
    ) -> Option<Self> {
        super::scopes::compatible(manifest.project(), project).then_some(Self {
            manifest,
            project,
            lookup,
        })
    }

    pub(crate) fn matches(&self, project: &Project) -> bool {
        std::ptr::eq(self.project, project)
    }

    pub(crate) fn signal(
        &self,
        path: &[ClipId],
        clip: ClipId,
        outer: Time,
        owner_matches: bool,
    ) -> Option<VisualSignals> {
        let source = if owner_matches {
            match self.manifest.request(path, clip, outer) {
                Ok(ScopedRequest::Source(source)) => Ok(source),
                Ok(ScopedRequest::Unbound) => Err(ScopeError::SourceUnavailable),
                Err(error) => Err(error),
            }
        } else {
            Err(ScopeError::SourceUnavailable)
        };
        let valid = source.is_ok();
        let value = (self.lookup)(VisualRequest {
            path,
            clip,
            outer,
            source,
        });
        valid.then_some(value).flatten()
    }
}
