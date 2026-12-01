//! One request owns decoding, snapshots and the child until native teardown.
pub(crate) mod source_identity;
mod word_points;

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::thread::JoinHandle;
use std::time::SystemTime;

use super::backend::{self, Language, RuntimeConfig};
use ct_engine::transcription::{ClipClock, Cue, PreparedAudio, RawSegment, RequestLimit};
use ct_model::Time;
use ct_model::transcript::{
    TranscriptAnalysis, TranscriptProvenance, TranscriptSegmentData, TranscriptTiming,
    TranscriptTimingPrecision,
};
use source_identity::SourcePin;

#[derive(Clone)]
pub struct Request {
    pub path: PathBuf,
    pub stream: usize,
    pub crop: Range<Time>,
    pub clock: ClipClock,
    pub runtime: RuntimeConfig,
    pub language: Language,
    /// The profile's own budget, or `Long7200` for a long source that is
    /// recognized in windows (Turbo only).
    pub limit: RequestLimit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceSnapshot {
    path: PathBuf,
    length: u64,
    modified: SystemTime,
    created: Option<SystemTime>,
}
impl SourceSnapshot {
    pub fn capture(path: &Path) -> Result<Self, String> {
        let canonical = path.canonicalize().map_err(|_| "source unavailable")?;
        let metadata = std::fs::metadata(&canonical).map_err(|_| "source unavailable")?;
        if !metadata.is_file() {
            return Err("source is not a regular file".into());
        }
        Ok(Self {
            path: canonical,
            length: metadata.len(),
            modified: metadata
                .modified()
                .map_err(|_| "source modification identity unavailable")?,
            created: metadata.created().ok(),
        })
    }
    pub fn matches(&self, path: &Path) -> bool {
        Self::capture(path).is_ok_and(|current| current == *self)
    }
}

#[derive(Debug, Clone)]
pub struct Report {
    pub cues: Vec<Cue>,
    pub source: SourceSnapshot,
    /// Raw source-time evidence, never reconstructed from mapped caption ticks.
    /// Existing synthetic controller reports may deliberately have no analysis.
    pub analysis: Option<TranscriptAnalysis>,
}
#[derive(Debug, Clone)]
pub enum Status {
    Preparing,
    Starting,
    Recognizing,
    /// A long source: window `.0` (from zero) of `.1` is being recognized.
    RecognizingPart(usize, usize),
    Ready(Arc<Report>),
    Cancelled,
    Failed(String),
}
pub struct Worker {
    cancelled: Arc<AtomicBool>,
    state: Arc<Mutex<Status>>,
    thread: Option<JoinHandle<()>>,
}
impl Worker {
    pub fn spawn(request: Request, repaint: Arc<dyn Fn() + Send + Sync>) -> Result<Self, String> {
        Self::start_using(request, repaint, run)
    }

    fn start_using(
        request: Request,
        repaint: Arc<dyn Fn() + Send + Sync>,
        operation: impl FnOnce(&Request, &AtomicBool, &dyn Fn(Status)) -> Result<Report, String>
        + Send
        + 'static,
    ) -> Result<Self, String> {
        let cancelled = Arc::new(AtomicBool::new(false));
        let state = Arc::new(Mutex::new(Status::Preparing));
        let signal = cancelled.clone();
        let output = state.clone();
        let thread = std::thread::Builder::new()
            .name("caption-generation".into())
            .spawn(move || {
                let publish = |status| {
                    if !signal.load(Ordering::Acquire) {
                        *output.lock().unwrap_or_else(|e| e.into_inner()) = status;
                        repaint();
                    }
                };
                // Backend RAII owns child kill/reap even on a worker panic. A panic
                // is terminal and cannot publish partial cue data.
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    operation(&request, &signal, &publish)
                }));
                let terminal = if signal.load(Ordering::Acquire) {
                    Status::Cancelled
                } else {
                    match result {
                        Ok(Ok(report)) => Status::Ready(Arc::new(report)),
                        Ok(Err(error)) => Status::Failed(error),
                        Err(_) => Status::Failed("caption worker failed".into()),
                    }
                };
                *output.lock().unwrap_or_else(|e| e.into_inner()) = terminal;
                repaint();
            })
            .map_err(|_| "could not start caption worker".to_string())?;
        Ok(Self {
            cancelled,
            state,
            thread: Some(thread),
        })
    }

    pub fn status(&self) -> Status {
        if self.cancelled.load(Ordering::Acquire) {
            return Status::Cancelled;
        }
        match self.state.try_lock() {
            Ok(state) => state.clone(),
            Err(std::sync::TryLockError::Poisoned(error)) => error.into_inner().clone(),
            Err(std::sync::TryLockError::WouldBlock) => Status::Preparing,
        }
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }
    pub fn retire(&mut self) -> bool {
        if !self.is_finished() {
            return false;
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        true
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel();
        // The worker retains the owned decoder/process and performs teardown;
        // a live JoinHandle is deliberately not joined on the UI thread.
    }
}

fn run(
    request: &Request,
    cancelled: &AtomicBool,
    publish: &dyn Fn(Status),
) -> Result<Report, String> {
    // The complete original-file hash and read pin are owned by this worker.
    // The pin remains alive through decoding, recognition and final admission.
    let source = SourcePin::open(&request.path, cancelled)?;
    let interrupted = || cancelled.load(Ordering::Acquire);
    let limit = request.limit;
    if limit == RequestLimit::Long7200
        && request.runtime.profile() != backend::ModelProfile::LargeV3TurboQ8
    {
        return Err("long sources need the Turbo profile".into());
    }
    let audio = ct_engine::transcription::read_audio_with_limit(
        &request.path,
        request.stream,
        request.crop.clone(),
        limit,
        &interrupted,
    )
    .map_err(|error| match error {
        ct_engine::transcription::Error::FrameLimit => "cap-generate-complete-limit".to_owned(),
        ct_engine::transcription::Error::RequestFrameLimit => {
            "cap-generate-request-limit".to_owned()
        }
        ct_engine::transcription::Error::ExtendedRequestFrameLimit => {
            "cap-generate-turbo-request-limit".to_owned()
        }
        ct_engine::transcription::Error::LongFrameLimit => "cap-generate-long-limit".to_owned(),
        error => error.to_string(),
    })?;
    if interrupted() {
        return Err("cancelled".into());
    }
    if limit != RequestLimit::Long7200
        && audio.frames > request.runtime.profile().max_frames() as u64
    {
        return Err("cap-generate-word-request-limit".into());
    }
    source.verify(&request.path, cancelled)?;
    publish(Status::Starting);
    let native = if limit == RequestLimit::Long7200 {
        recognize_windows(request, &audio, cancelled, publish).map(|segments| {
            backend::NativeResult {
                segments,
                tokens: None,
            }
        })
    } else if request.runtime.profile() == backend::ModelProfile::TurboWordPoints {
        backend::run_detailed(
            &request.runtime,
            &audio,
            request.language,
            cancelled,
            || publish(Status::Recognizing),
        )
    } else {
        backend::run(
            &request.runtime,
            &audio,
            request.language,
            cancelled,
            || publish(Status::Recognizing),
        )
        .map(|segments| backend::NativeResult {
            segments,
            tokens: None,
        })
    }
    .map_err(|error| match error.kind {
        backend::ErrorKind::ModelMismatch => "cap-generate-model-mismatch".to_owned(),
        backend::ErrorKind::Unavailable => "cap-generate-runtime-missing".to_owned(),
        _ => "cap-generate-failed".to_owned(),
    })?;
    admitted_report_with_tokens(
        request,
        &source,
        &audio,
        &native.segments,
        native.tokens.as_deref(),
        cancelled,
    )
}

/// 100 ms at 16 kHz: the unit in which a quiet cut point is searched.
const QUIET_FRAME: usize = 1_600;
/// How far before a window's limit a cut point is searched.
const WINDOW_SEARCH: usize = 60 * 16_000;

/// Contiguous windows of at most `max` samples that cover `pcm` exactly. Each
/// window but the last ends in the middle of the quietest 100 ms of its final
/// `search` samples (the latest one on a tie), so a cut rarely falls in a word.
pub(crate) fn long_windows(pcm: &[i16], max: usize, search: usize) -> Vec<Range<usize>> {
    assert!(max >= QUIET_FRAME && search >= QUIET_FRAME && search <= max);
    let mut windows = Vec::new();
    let mut start = 0;
    while pcm.len() - start > max {
        let limit = start + max;
        let mut best = (u64::MAX, limit);
        let mut frame = limit - search;
        while frame + QUIET_FRAME <= limit {
            let energy = pcm[frame..frame + QUIET_FRAME]
                .iter()
                .map(|&sample| (i64::from(sample) * i64::from(sample)) as u64)
                .sum::<u64>();
            if energy <= best.0 {
                best = (energy, frame + QUIET_FRAME / 2);
            }
            frame += QUIET_FRAME;
        }
        windows.push(start..best.1);
        start = best.1;
    }
    windows.push(start..pcm.len());
    windows
}

/// Recognizes a long source window by window with a fresh helper each, and
/// returns the segments with sample indices of the whole admitted audio.
fn recognize_windows(
    request: &Request,
    audio: &PreparedAudio,
    cancelled: &AtomicBool,
    publish: &dyn Fn(Status),
) -> Result<Vec<RawSegment>, backend::Error> {
    let windows = long_windows(
        &audio.pcm16,
        request.runtime.profile().max_frames(),
        WINDOW_SEARCH,
    );
    let total = windows.len();
    let mut segments = Vec::new();
    for (index, window) in windows.into_iter().enumerate() {
        let offset = window.start as i64;
        let part = backend::run_pcm(
            &request.runtime,
            &audio.pcm16[window],
            request.language,
            cancelled,
            || publish(Status::RecognizingPart(index, total)),
        )?;
        for mut segment in part.segments {
            segment.start_sample += offset;
            segment.end_sample += offset;
            segments.push(segment);
        }
    }
    Ok(segments)
}

#[cfg(test)]
fn admitted_report(
    request: &Request,
    source: &SourcePin,
    audio: &PreparedAudio,
    segments: &[RawSegment],
    cancelled: &AtomicBool,
) -> Result<Report, String> {
    admitted_report_with_tokens(request, source, audio, segments, None, cancelled)
}

fn admitted_report_with_tokens(
    request: &Request,
    source: &SourcePin,
    audio: &PreparedAudio,
    segments: &[RawSegment],
    tokens: Option<&[backend::RawTextToken]>,
    cancelled: &AtomicBool,
) -> Result<Report, String> {
    if cancelled.load(Ordering::Acquire) {
        return Err("cancelled".into());
    }
    let profile = request.runtime.profile();
    let long = request.limit == RequestLimit::Long7200;
    if !long && audio.frames > profile.max_frames() as u64 {
        return Err("cap-generate-word-request-limit".into());
    }
    if (profile == backend::ModelProfile::TurboWordPoints) != tokens.is_some() {
        return Err("word result/profile mismatch".into());
    }
    // Admit the complete native result first, preserving the old all-or-none
    // mapper and exact caption bytes. It neither drops nor reorders segments.
    let cues = ct_engine::transcription::admit_segments_with_limit(
        segments,
        audio,
        request.clock,
        request.limit,
    )
    .map_err(|error| error.to_string())?;
    if cancelled.load(Ordering::Acquire) {
        return Err("cancelled".into());
    }
    if long {
        // A saved transcript covers at most 600 source seconds in the project
        // format. A long source yields reviewed captions only, no saved analysis.
        source.verify(&request.path, cancelled)?;
        return Ok(Report {
            cues,
            source: source.snapshot().clone(),
            analysis: None,
        });
    }
    let mut saved_segments = Vec::new();
    saved_segments
        .try_reserve_exact(segments.len())
        .map_err(|_| "transcript allocation failed")?;
    for segment in segments {
        if cancelled.load(Ordering::Acquire) {
            return Err("cancelled".into());
        }
        saved_segments.push(TranscriptSegmentData {
            start_sample: u64::try_from(segment.start_sample)
                .map_err(|_| "invalid transcript sample")?,
            end_sample: u64::try_from(segment.end_sample)
                .map_err(|_| "invalid transcript sample")?,
            original_text: segment.text.clone(),
            reviewed_text: segment.text.clone(),
        });
    }
    let analysis = TranscriptAnalysis {
        fingerprint: source.fingerprint().clone(),
        provenance: TranscriptProvenance {
            language: request.language.code().into(),
            engine_revision: "f049fff95a089aa9969deb009cdd4892b3e74916".into(),
            helper_build: profile.build_id().into(),
            model_sha256: profile.model_sha().into(),
            vad_sha256: backend::VAD_SHA.into(),
            decoder_policy: "ffmpeg-original-global-continuous-mono16k-pcm16-ceil-ceil-v1".into(),
            recognition_policy: match profile {
                backend::ModelProfile::SmallQ8 => "small-q8-r4-silero-span-concat-cpu4-v1",
                backend::ModelProfile::LargeV3TurboQ8 => {
                    "large-v3-turbo-q8-vad-islands-context8000-support-cpu4-v1"
                }
                backend::ModelProfile::TurboWordPoints => {
                    "turbo-q8-vad-islands-dtw-supported-first-lexical-point-v1"
                }
            }
            .into(),
        },
        timing: TranscriptTiming {
            rate: ct_engine::transcription::SAMPLE_RATE,
            precision: match audio.source_timing.precision {
                ct_media::AudioTimingPrecision::Exact => TranscriptTimingPrecision::Exact,
                ct_media::AudioTimingPrecision::QuantizedConsistent => {
                    TranscriptTimingPrecision::QuantizedConsistent
                }
            },
            source_origin: audio.source_timing.origin,
            source_frames: audio.source_timing.output_frames,
            retained_start: audio.source_frames.start,
            retained_end: audio.source_frames.end,
            requested_start: audio.requested_crop.start,
            requested_end: audio.requested_crop.end,
        },
        segments: saved_segments,
        word_points: tokens
            .map(|tokens| word_points::reconstruct(segments, tokens, audio.frames, cancelled))
            .transpose()?
            .flatten(),
    };
    analysis.validate().map_err(|error| error.to_string())?;
    source.verify(&request.path, cancelled)?;
    Ok(Report {
        cues,
        source: source.snapshot().clone(),
        analysis: Some(analysis),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn request(directory: &Path) -> Request {
        let path = directory.join("owned-source");
        std::fs::write(&path, b"owned").unwrap();
        Request {
            path: path.clone(),
            stream: 0,
            crop: Time::ZERO..Time::from_seconds(1.0),
            clock: ClipClock {
                start: Time::ZERO,
                source_in: Time::ZERO,
                duration: Time::from_seconds(1.0),
                speed_ppm: 1_000_000,
            },
            runtime: RuntimeConfig::installed(path.clone(), path).unwrap(),
            language: Language::English,
            limit: RequestLimit::Standard60,
        }
    }
    fn wait(worker: &mut Worker) {
        let until = Instant::now() + Duration::from_secs(10);
        while !worker.is_finished() {
            assert!(Instant::now() < until, "owned worker failed to retire");
            std::thread::yield_now();
        }
        assert!(worker.retire());
    }
    #[test]
    fn cancelled_owner_rejects_late_result_and_cannot_retire_before_teardown() {
        let directory = tempfile::tempdir().unwrap();
        let (entered_tx, entered_rx) = crossbeam_channel::bounded(1);
        let (release_tx, release_rx) = crossbeam_channel::bounded(1);
        let mut worker = Worker::start_using(
            request(directory.path()),
            Arc::new(|| {}),
            move |request, _, publish| {
                entered_tx.send(()).unwrap();
                release_rx.recv_timeout(Duration::from_secs(10)).unwrap();
                publish(Status::Recognizing);
                Ok(Report {
                    cues: vec![],
                    source: SourceSnapshot::capture(&request.path).unwrap(),
                    analysis: None,
                })
            },
        )
        .unwrap();
        entered_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        worker.cancel();
        assert!(matches!(worker.status(), Status::Cancelled));
        assert!(!worker.retire(), "cancel is not native teardown completion");
        release_tx.send(()).unwrap();
        wait(&mut worker);
        assert!(
            matches!(worker.status(), Status::Cancelled),
            "late success cannot revive authority"
        );
    }
    #[test]
    fn dropped_worker_signals_owner_and_keeps_teardown_on_owned_thread() {
        let directory = tempfile::tempdir().unwrap();
        let (entered_tx, entered_rx) = crossbeam_channel::bounded(1);
        let (finished_tx, finished_rx) = crossbeam_channel::bounded(1);
        let worker = Worker::start_using(
            request(directory.path()),
            Arc::new(|| {}),
            move |_, cancel, _| {
                entered_tx.send(()).unwrap();
                let until = Instant::now() + Duration::from_secs(10);
                while !cancel.load(Ordering::Acquire) {
                    assert!(Instant::now() < until);
                    std::thread::yield_now();
                }
                finished_tx.send(()).unwrap();
                Err("cancelled".into())
            },
        )
        .unwrap();
        entered_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        drop(worker);
        finished_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    }
    #[test]
    fn unchanged_metadata_matches_but_owned_source_replacement_is_refused() {
        let directory = tempfile::tempdir().unwrap();
        let request = request(directory.path());
        let source = SourceSnapshot::capture(&request.path).unwrap();
        assert!(source.matches(&request.path));
        std::fs::write(&request.path, b"different-sized-owned-source").unwrap();
        assert!(!source.matches(&request.path));
        std::fs::remove_file(&request.path).unwrap();
        assert!(!source.matches(&request.path));
    }
}

#[cfg(test)]
#[path = "worker/long_crop_tests.rs"]
mod long_crop_tests;

#[cfg(test)]
#[path = "worker/analysis_tests.rs"]
mod analysis_tests;

#[cfg(test)]
#[path = "worker/long_window_tests.rs"]
mod long_window_tests;

#[cfg(all(test, windows))]
#[path = "worker/native_long_window_tests.rs"]
mod native_long_window_tests;
