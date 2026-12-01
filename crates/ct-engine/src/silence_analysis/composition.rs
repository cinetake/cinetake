//! Bounded silence suggestions from the actual post-master focused composition.
//! No source-EOF claim: success covers the authored output interval only.
use std::sync::Arc;

use ct_audio::silence::{SilenceDetector, SilenceError, SilenceSettings, SilenceSpan};
use ct_model::{Project, Time};

use super::{Candidate, Limits};

mod domain;
mod source;
mod task;
pub use source::SourceFile;
pub use task::{Repaint, Status, Task};

pub const MAX_SECONDS: u64 = 600;
pub const MAX_CLIPS: usize = 512;
pub const MAX_SOURCE_FILES: usize = 128;
pub const MAX_GROUP_DEPTH: usize = 16;
pub const TICKS_PER_FRAME: i64 = 14_700;

#[derive(Debug, Clone)]
pub struct Request {
    pub project: Arc<Project>,
    pub settings: SilenceSettings,
    pub limits: Limits,
}

impl Request {
    /// Pure model/settings validation; no files or native decoder are opened.
    pub fn validate(&self) -> Result<(), Error> {
        SilenceDetector::new(self.settings)?;
        let end = domain::plan(&self.project)?.end;
        if self.limits.max_frames == 0
            || self.limits.max_frames > super::MAX_FRAMES
            || self.limits.max_candidates > super::MAX_CANDIDATES
            || frames(end)? > self.limits.max_frames
        {
            return Err(Error::Limit);
        }
        Ok(())
    }
}

#[derive(Debug)]
pub struct Report {
    pub candidates: Vec<Candidate>,
    pub source_files: Vec<SourceFile>,
    pub rendered_frames: u64,
    pub end: Time,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("composition silence analysis was cancelled")]
    Cancelled,
    #[error("composition is outside the supported silence-analysis domain")]
    Unsupported,
    #[error("composition silence analysis exceeded its resource budget")]
    Limit,
    #[error("composition has no unmuted moving media audio or click-feedback binding")]
    NoAudio,
    #[error("composition audio source failed: {0}")]
    Source(String),
    #[error("could not allocate composition silence candidates")]
    Allocation,
    #[error("composition silence worker failed")]
    Worker,
    #[error(transparent)]
    Detector(#[from] SilenceError),
}

/// Authored focus end, with checked clocks before any ordinary unchecked helpers.
pub fn scope_end(project: &Project) -> Result<Time, Error> {
    domain::scope_end(project)
}

/// Pure snapshot inventory. The app must confirm Ready/library generation before
/// taking its Project snapshot; those runtime states are not stored in Project.
/// This first domain deliberately includes every unmuted moving group subtree,
/// even bindings outside its trimmed window. It is a conservative source superset,
/// not an exact temporal audibility query; unused media-table entries do not count.
/// Explicit click-feedback video bindings are included even without native audio.
pub fn audio_media(project: &Project) -> Result<Vec<ct_model::MediaId>, Error> {
    Ok(domain::plan(project)?.media)
}

/// Canonical stereo48k output, rendered once from zero in bounded chunks. Results
/// stay provisional until all output, cancellation and source observations pass.
pub fn analyze(request: &Request, interrupted: &dyn Fn() -> bool) -> Result<Report, Error> {
    request.validate()?;
    check_cancel(interrupted)?;
    let plan = domain::plan(&request.project)?;
    let mut source_files = Vec::new();
    for path in &plan.paths {
        check_cancel(interrupted)?;
        source_files.push(SourceFile::capture(path)?);
    }
    check_cancel(interrupted)?;
    let total = frames(plan.end)?;
    let candidates = ct_media::restricted_input::with_primary_files_only(|| {
        let mut mixer =
            crate::mixer::CheckedMixer::new(request.project.clone()).map_err(mix_error)?;
        collect(request, plan.end, total, interrupted, |start, samples| {
            mixer
                .render_interruptible(start, samples, interrupted)
                .map_err(mix_error)?;
            if mixer.position() != start + (samples.len() / 2) as u64 {
                return Err(Error::Source("mixed output position mismatch".into()));
            }
            Ok(())
        })
        // The owned mixer and all decoder/DSP state drop before publication and
        // before the one-shot Task may report actual thread retirement.
    })?;
    check_cancel(interrupted)?;
    for source in &source_files {
        check_cancel(interrupted)?;
        if !source.current() {
            return Err(Error::Source("source changed during analysis".into()));
        }
    }
    check_cancel(interrupted)?;
    Ok(Report {
        candidates,
        source_files,
        rendered_frames: total,
        end: plan.end,
    })
}

fn detail(error: impl std::fmt::Display) -> String {
    error.to_string().chars().take(512).collect()
}

fn mix_error(error: crate::mixer::CheckedMixError) -> Error {
    match error {
        crate::mixer::CheckedMixError::Interrupted => Error::Cancelled,
        crate::mixer::CheckedMixError::Unsupported(_) => Error::Unsupported,
        other => Error::Source(detail(other)),
    }
}

fn check_cancel(interrupted: &dyn Fn() -> bool) -> Result<(), Error> {
    if interrupted() {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

fn frames(end: Time) -> Result<u64, Error> {
    let ticks = i128::from(end.ticks());
    if ticks <= 0 {
        return Err(Error::NoAudio);
    }
    u64::try_from((ticks + i128::from(TICKS_PER_FRAME) - 1) / i128::from(TICKS_PER_FRAME))
        .map_err(|_| Error::Limit)
}

fn frame_time(frame: u64, end: Time) -> Result<Time, Error> {
    let ticks = i128::from(frame) * i128::from(TICKS_PER_FRAME);
    i64::try_from(ticks.min(i128::from(end.ticks())))
        .map(Time)
        .map_err(|_| Error::Limit)
}

fn candidate(span: SilenceSpan, end: Time) -> Result<Candidate, Error> {
    let result = Candidate {
        quiet: frame_time(span.quiet.start, end)?..frame_time(span.quiet.end, end)?,
        cut: frame_time(span.cut.start, end)?..frame_time(span.cut.end, end)?,
    };
    if result.quiet.start < result.quiet.end && result.cut.start < result.cut.end {
        Ok(result)
    } else {
        Err(Error::Unsupported)
    }
}

fn collect(
    request: &Request,
    end: Time,
    total: u64,
    interrupted: &dyn Fn() -> bool,
    mut render: impl FnMut(u64, &mut [f32]) -> Result<(), Error>,
) -> Result<Vec<Candidate>, Error> {
    let mut detector = SilenceDetector::new(request.settings)?;
    let mut candidates = Vec::new();
    let mut output = [0.0; crate::mixer::CHUNK_FRAMES * 2];
    let mut emit = |span: SilenceSpan| -> Result<(), Error> {
        if candidates.len() >= request.limits.max_candidates {
            return Err(Error::Limit);
        }
        if candidates.len() == candidates.capacity() {
            candidates
                .try_reserve_exact((request.limits.max_candidates - candidates.len()).min(256))
                .map_err(|_| Error::Allocation)?;
        }
        candidates.push(candidate(span, end)?);
        Ok(())
    };
    while detector.position() < total {
        check_cancel(interrupted)?;
        let from = detector.position();
        let count = (total - from).min(crate::mixer::CHUNK_FRAMES as u64) as usize;
        let samples = &mut output[..count * 2];
        samples.fill(0.0);
        render(from, samples)?;
        check_cancel(interrupted)?;
        let mut failure = None;
        detector.push(samples, |span| {
            if failure.is_none() {
                failure = emit(span).err();
            }
        })?;
        if let Some(error) = failure {
            return Err(error);
        }
    }
    let mut failure = None;
    detector.finish(|span| {
        if failure.is_none() {
            failure = emit(span).err();
        }
    });
    if let Some(error) = failure {
        return Err(error);
    }
    check_cancel(interrupted)?;
    Ok(candidates)
}

#[cfg(test)]
mod tests;
