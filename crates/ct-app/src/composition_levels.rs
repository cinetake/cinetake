//! One asynchronous analysis owner for the focused composition and its local buses.
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use ct_engine::audio_levels::scopes::{ScopeError, ScopeManifest, ScopedWorker, SourceKey};
use ct_engine::audio_levels::worker::{Repaint, WorkerError};
use ct_engine::audio_levels::{AnalysisConfig, PayloadMode};
use ct_model::{ClipId, Project, Time};

#[cfg(test)]
use ct_engine::mixer::{AudioChange, audio_change};

pub mod commands;
mod frame;
mod generation;
mod legacy;
mod status;
mod waveform;
use frame::OwnedDemand;
pub use status::{Status, show_status};

/// Runtime scope identity; history can recycle serialized clip IDs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    pub document: u64,
    pub epoch: u64,
    pub path: Vec<ClipId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp(u64);

pub struct CompositionLevels {
    worker: Option<ScopedWorker>,
    repaint: Repaint,
    // Current visual project; a compatible accepted manifest may be older.
    snapshot: Option<Arc<Project>>,
    manifest: Option<Arc<ScopeManifest>>,
    scope: Option<Scope>,
    revision: Option<u64>,
    generation: u64,
    active: bool,
    // Legacy global capability only. Native capacities come from the manifest.
    config: AnalysisConfig,
    startup_error: Option<WorkerError>,
    last_error: Option<WorkerError>,
    admission_error: Option<ScopeError>,
    last_request: Option<(Time, usize)>,
    frame_request: Option<(Time, usize)>,
    frame_results: Vec<(Time, Status)>,
    observations: BTreeMap<(SourceKey, u64), Status>,
    demands: BTreeMap<SourceKey, OwnedDemand>,
    submitted: Option<Vec<(SourceKey, u64, usize)>>,
    waiting: bool,
}

impl CompositionLevels {
    pub fn new(ctx: &egui::Context) -> Self {
        let ctx = ctx.clone();
        Self::with_repaint(Arc::new(move || ctx.request_repaint()))
    }

    fn with_repaint(repaint: Repaint) -> Self {
        Self {
            worker: None,
            repaint,
            snapshot: None,
            manifest: None,
            scope: None,
            revision: None,
            generation: 0,
            active: false,
            config: AnalysisConfig::default(),
            startup_error: None,
            last_error: None,
            admission_error: None,
            last_request: None,
            frame_request: None,
            frame_results: Vec::new(),
            observations: BTreeMap::new(),
            demands: BTreeMap::new(),
            submitted: None,
            waiting: false,
        }
    }

    /// Cached observations and complete demands belong to this UI pass only.
    pub fn begin_frame(&mut self) {
        self.frame_results.clear();
        self.frame_request = None;
        self.observations.clear();
        self.demands.clear();
        self.waiting = false;
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn is_waiting(&self) -> bool {
        self.active && self.waiting
    }

    pub fn can_retry(&self) -> bool {
        self.active
            && self.manifest.is_some()
            && (self.startup_error.is_some() || self.last_error.is_some())
    }

    pub fn stamp(&self) -> Stamp {
        Stamp(self.generation)
    }

    fn new_generation(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.startup_error = None;
        self.last_error = None;
        self.admission_error = None;
        self.last_request = None;
        self.submitted = None;
        self.begin_frame();
    }

    fn remember(&mut self, status: &Status) {
        self.waiting |= *status == Status::Pending;
        if let Status::Failed(error) = status {
            self.last_error = Some(error.clone());
        }
    }

    fn unavailable(&self) -> Option<Status> {
        self.admission_error
            .clone()
            .map(Status::Unavailable)
            .or_else(|| self.startup_error.clone().map(Status::Failed))
    }
}

fn pending_repaint(ctx: &egui::Context, status: Status) -> Status {
    if status == Status::Pending {
        // Contention may hide completed paused data without a later publication.
        ctx.request_repaint_after(Duration::from_millis(40));
    }
    status
}

#[cfg(test)]
mod tests;
