//! The only native source-reading path. All candidates remain private until EOF.

use ct_audio::silence::{SilenceDetector, SilenceSpan};
use ct_media::{AudioChunk, AudioDecodePolicy, AudioDecoder};
use ct_model::time::TICKS_PER_SECOND;

use super::*;

pub(super) trait Reader {
    fn next(&mut self, interrupted: &dyn Fn() -> bool) -> Result<Option<AudioChunk>, MediaError>;
    fn evidence(&self) -> Option<AudioTimingEvidence>;
}

impl Reader for AudioDecoder {
    fn next(&mut self, interrupted: &dyn Fn() -> bool) -> Result<Option<AudioChunk>, MediaError> {
        self.next_chunk_interruptible(interrupted)
    }

    fn evidence(&self) -> Option<AudioTimingEvidence> {
        self.timing_evidence()
    }
}

pub(super) fn analyze(
    request: &Request,
    interrupted: &dyn Fn() -> bool,
) -> Result<Report, AnalysisError> {
    request.validate()?;
    check_cancelled(interrupted)?;
    let mut reader = AudioDecoder::open_with_policy(
        &request.source.path,
        request.source.stream_index,
        SAMPLE_RATE,
        2,
        AudioDecodePolicy::RequireContinuousTiming,
    )?;
    analyze_reader(request, interrupted, &mut reader)
}

pub(super) fn analyze_reader(
    request: &Request,
    interrupted: &dyn Fn() -> bool,
    reader: &mut dyn Reader,
) -> Result<Report, AnalysisError> {
    request.validate()?;
    let mut detector = SilenceDetector::new(request.settings)?;
    let mut spans = Vec::new();
    loop {
        check_cancelled(interrupted)?;
        let chunk = match reader.next(interrupted) {
            Err(MediaError::Cancelled) => return Err(AnalysisError::Cancelled),
            result => result?,
        };
        check_cancelled(interrupted)?;
        let Some(chunk) = chunk else { break };
        let frames =
            u64::try_from(chunk.samples.len() / 2).map_err(|_| AnalysisError::FrameLimit)?;
        if frames
            > request
                .limits
                .max_frames
                .saturating_sub(detector.position())
        {
            return Err(AnalysisError::FrameLimit);
        }
        let mut failure = None;
        detector.push(&chunk.samples, |span| {
            collect(
                &mut spans,
                span,
                request.limits.max_candidates,
                &mut failure,
            )
        })?;
        if let Some(error) = failure {
            return Err(error);
        }
    }
    if detector.position() == 0 {
        return Err(AnalysisError::NoAudio);
    }
    let timing = reader.evidence().ok_or(AnalysisError::CoverageMismatch)?;
    if timing.output_frames != detector.position()
        || frame_time(timing.origin, timing.output_frames)? != timing.end
    {
        return Err(AnalysisError::CoverageMismatch);
    }
    if !timing.mono_stereo_only {
        return Err(AnalysisError::UnsupportedChannelLayout);
    }
    let mut failure = None;
    detector.finish(|span| {
        collect(
            &mut spans,
            span,
            request.limits.max_candidates,
            &mut failure,
        )
    });
    if let Some(error) = failure {
        return Err(error);
    }
    // Reuse the bounded span storage only until the source-time result exists.
    // Combined temporary/results payload stays below twice the candidate budget.
    let mut candidates = Vec::new();
    candidates
        .try_reserve_exact(spans.len())
        .map_err(|_| AnalysisError::Allocation)?;
    for span in spans {
        candidates.push(Candidate {
            quiet: frame_time(timing.origin, span.quiet.start)?
                ..frame_time(timing.origin, span.quiet.end)?,
            cut: frame_time(timing.origin, span.cut.start)?
                ..frame_time(timing.origin, span.cut.end)?,
        });
    }
    check_cancelled(interrupted)?;
    Ok(Report {
        source: request.source.clone(),
        timing,
        candidates,
    })
}

fn collect(
    spans: &mut Vec<SilenceSpan>,
    span: SilenceSpan,
    limit: usize,
    failure: &mut Option<AnalysisError>,
) {
    if failure.is_some() {
        return;
    }
    if spans.len() == limit {
        *failure = Some(AnalysisError::CandidateLimit);
    } else if spans.len() == spans.capacity()
        && spans
            .try_reserve_exact((limit - spans.len()).min(256))
            .is_err()
    {
        *failure = Some(AnalysisError::Allocation);
    } else {
        spans.push(span);
    }
}

pub(super) fn frame_time(origin: Time, frame: u64) -> Result<Time, AnalysisError> {
    let ticks = i128::from(origin.ticks())
        + i128::from(frame) * i128::from(TICKS_PER_SECOND / i64::from(SAMPLE_RATE));
    i64::try_from(ticks)
        .map(Time::from_ticks)
        .map_err(|_| AnalysisError::TimeOverflow)
}

fn check_cancelled(interrupted: &dyn Fn() -> bool) -> Result<(), AnalysisError> {
    if interrupted() {
        Err(AnalysisError::Cancelled)
    } else {
        Ok(())
    }
}
