//! Selected-source and explicit focused-composition quiet review and cuts.
use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use ct_engine::silence_analysis::worker::{Status, Ticket, Worker, WorkerError};
use ct_engine::silence_analysis::{AnalysisError, Limits, MAX_FRAMES, Request, SAMPLE_RATE};
use ct_media::AudioTimingPrecision;
use ct_model::{Clip, Time};
use egui::Context;

use crate::EditorApp;
pub mod batch;
mod batch_panel;
pub mod commands;
pub mod composition;
mod cut_panel;
mod cuts;
mod identity;
mod mapping;
mod navigation;
mod panel;
mod results;
mod runtime;
pub use cuts::{CutError, adjust, apply, current_cut, review_bounds};
pub use navigation::{Direction, navigate};
pub use panel::show;
pub use runtime::{cancel, select, start, update};

/// Actual selection/focus transitions revoke destructive review authority before
/// the next update. The user's timeline range and the worker's custody stay put.
pub fn selection_changed(app: &mut EditorApp) {
    let review = &mut app.silence_review;
    if review.composition.has_authority() {
        review.composition.invalidate(Phase::Stale);
    }
    if review.job.is_some()
        || !review.ranges.is_empty()
        || !review.marked.ranges.is_empty()
        || review.reveal_result.is_some()
    {
        review.invalidate(Phase::Stale);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub threshold_db: f32,
    pub minimum_ms: u32,
    pub padding_ms: u32,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            threshold_db: -45.0,
            minimum_ms: 500,
            padding_ms: 100,
        }
    }
}
impl Settings {
    fn analysis_settings(self) -> ct_audio::silence::SilenceSettings {
        ct_audio::silence::SilenceSettings {
            threshold_db: self.threshold_db,
            window_frames: SAMPLE_RATE / 100,
            minimum_frames: u64::from(self.minimum_ms) * u64::from(SAMPLE_RATE) / 1000,
            keep_start_frames: u64::from(self.padding_ms) * u64::from(SAMPLE_RATE) / 1000,
            keep_end_frames: u64::from(self.padding_ms) * u64::from(SAMPLE_RATE) / 1000,
        }
    }
    fn request(self, source: ct_engine::silence_analysis::Source) -> Request {
        Request {
            source,
            settings: self.analysis_settings(),
            limits: Limits {
                max_frames: MAX_FRAMES,
                max_candidates: 10_000,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Pending,
    Ready,
    Cancelled,
    Failed,
    Stale,
}

struct Job {
    stamp: identity::Stamp,
    clip: Clip,
    ticket: Ticket,
}

pub struct Review {
    pub settings: Settings,
    pub composition: composition::Review,
    worker: Option<Worker>,
    repaint: ct_engine::silence_analysis::worker::Repaint,
    job: Option<Job>,
    phase: Phase,
    ranges: Vec<Range<Time>>,
    marked: batch::Marked,
    quantized: bool,
    scroll_to_results: bool,
    reveal_result: Option<usize>,
    error_key: &'static str,
}
impl Review {
    pub fn new(ctx: &Context) -> Self {
        let ctx = ctx.clone();
        Self {
            settings: Settings::default(),
            composition: Default::default(),
            worker: None,
            repaint: Arc::new(move || ctx.request_repaint()),
            job: None,
            phase: Phase::Idle,
            ranges: Vec::new(),
            marked: Default::default(),
            quantized: false,
            scroll_to_results: false,
            reveal_result: None,
            error_key: "silence-failed",
        }
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn ranges(&self) -> &[Range<Time>] {
        &self.ranges
    }
    fn invalidate(&mut self, phase: Phase) {
        if let Some(job) = self.job.take()
            && let Some(worker) = &self.worker
        {
            worker.cancel(&job.ticket);
        }
        self.phase = phase;
        self.ranges.clear();
        self.marked.reset();
        self.quantized = false;
        self.scroll_to_results = false;
        self.reveal_result = None;
    }
    fn failed(&mut self, error: &WorkerError) {
        log::warn!("silence review analysis failed: {error}");
        self.error_key = match error {
            WorkerError::Analysis(AnalysisError::FrameLimit | AnalysisError::CandidateLimit) => {
                "silence-limit"
            }
            WorkerError::Analysis(AnalysisError::UnsupportedChannelLayout) => "silence-layout",
            _ => "silence-failed",
        };
        self.phase = Phase::Failed;
        self.ranges.clear();
        self.marked.reset();
        self.reveal_result = None;
    }
}

#[cfg(test)]
mod tests;
