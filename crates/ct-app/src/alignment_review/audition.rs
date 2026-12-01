//! Bounded audio-only audition. The controller owns source/document freshness.
//!
//! No output is opened here. The UI supplies the explicitly opened output (or a
//! manual output in tests), and remains its only producer. Rendering owns no
//! device and publishes a complete pair only after its worker has been joined.

use std::ops::Range;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{Receiver, sync_channel},
};
use std::thread::JoinHandle;

use ct_audio::{AudioOutput, AudioSink};
use ct_engine::{audio_analysis::AudioAnalysis, mixer::OfflineMixer};
use ct_model::{Project, Time, time::TICKS_PER_SECOND};

const BLOCK_FRAMES: usize = 2_048;
const MAX_SECONDS: i128 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Original,
    Aligned,
}

/// Typed failures are mapped to localized messages by the controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Error {
    UnsupportedRate(u32),
    RateMismatch { expected: u32, actual: u32 },
    InvalidWindow,
    TimeOverflow,
    Allocation,
    Nonfinite,
    Cancelled,
    WorkerStart,
    WorkerFailed,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedRate(rate) => write!(f, "unsupported audition sample rate: {rate}"),
            Self::RateMismatch { expected, actual } => {
                write!(
                    f,
                    "audition sample rate mismatch: expected {expected}, got {actual}"
                )
            }
            Self::InvalidWindow => f.write_str("invalid audition window"),
            Self::TimeOverflow => f.write_str("audition clock is not representable"),
            Self::Allocation => f.write_str("cannot allocate bounded audition storage"),
            Self::Nonfinite => f.write_str("audition contains a nonfinite sample"),
            Self::Cancelled => f.write_str("audition cancelled"),
            Self::WorkerStart => f.write_str("could not start audition worker"),
            Self::WorkerFailed => f.write_str("audition worker failed"),
        }
    }
}

impl std::error::Error for Error {}

pub(crate) struct RenderRequest {
    pub original: Arc<Project>,
    pub aligned: Arc<Project>,
    pub window: Range<Time>,
    pub rate: u32,
}

/// Only the render path constructs these immutable, finite, equally sized buffers.
pub(crate) struct PreparedPair {
    original: Vec<f32>,
    aligned: Vec<f32>,
    rate: u32,
    frames: usize,
    window: Range<Time>,
}

impl PreparedPair {
    pub fn sample_rate(&self) -> u32 {
        self.rate
    }

    pub fn frame_count(&self) -> usize {
        self.frames
    }

    /// Actual half-open device-grid anchors after ceil/ceil membership.
    pub fn window(&self) -> Range<Time> {
        self.window.clone()
    }

    fn samples(&self, mode: Mode) -> &[f32] {
        match mode {
            Mode::Original => &self.original,
            Mode::Aligned => &self.aligned,
        }
    }
}

struct FrameWindow {
    first: i64,
    frames: usize,
    ticks_per_frame: i64,
    window: Range<Time>,
}

fn check_rate(rate: u32) -> Result<(), Error> {
    if !(8_000..=192_000).contains(&rate) || TICKS_PER_SECOND % i64::from(rate) != 0 {
        return Err(Error::UnsupportedRate(rate));
    }
    Ok(())
}

fn frame_window(window: &Range<Time>, rate: u32) -> Result<FrameWindow, Error> {
    check_rate(rate)?;
    let start = i128::from(window.start.ticks());
    let end = i128::from(window.end.ticks());
    let ticks = i128::from(TICKS_PER_SECOND);
    if start < 0 || start >= end || end - start > MAX_SECONDS * ticks {
        return Err(Error::InvalidWindow);
    }
    let ceil = |time: i128| (time * i128::from(rate) + ticks - 1) / ticks;
    let first = i64::try_from(ceil(start)).map_err(|_| Error::TimeOverflow)?;
    let last = i64::try_from(ceil(end)).map_err(|_| Error::TimeOverflow)?;
    let frames = usize::try_from(last - first).map_err(|_| Error::TimeOverflow)?;
    if frames == 0 || frames as u128 > MAX_SECONDS as u128 * u128::from(rate) {
        return Err(Error::InvalidWindow);
    }
    let ticks_per_frame = TICKS_PER_SECOND / i64::from(rate);
    let at = |index: i64| {
        index
            .checked_mul(ticks_per_frame)
            .map(Time::from_ticks)
            .ok_or(Error::TimeOverflow)
    };
    Ok(FrameWindow {
        first,
        frames,
        ticks_per_frame,
        window: at(first)?..at(last)?,
    })
}

fn check_cancelled(cancelled: &AtomicBool) -> Result<(), Error> {
    if cancelled.load(Ordering::Acquire) {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

fn render_one(
    project: Arc<Project>,
    rate: u32,
    window: &FrameWindow,
    analysis: AudioAnalysis,
    cancelled: &AtomicBool,
) -> Result<Vec<f32>, Error> {
    check_cancelled(cancelled)?;
    let length = window.frames.checked_mul(2).ok_or(Error::Allocation)?;
    let mut samples = Vec::new();
    samples
        .try_reserve_exact(length)
        .map_err(|_| Error::Allocation)?;
    samples.resize(length, 0.0);
    let mut mixer = OfflineMixer::new(project, rate).with_analysis(analysis);
    for offset in (0..window.frames).step_by(BLOCK_FRAMES) {
        check_cancelled(cancelled)?;
        let count = BLOCK_FRAMES.min(window.frames - offset);
        let index = window
            .first
            .checked_add(i64::try_from(offset).map_err(|_| Error::TimeOverflow)?)
            .ok_or(Error::TimeOverflow)?;
        let ticks = index
            .checked_mul(window.ticks_per_frame)
            .ok_or(Error::TimeOverflow)?;
        let block = &mut samples[offset * 2..(offset + count) * 2];
        mixer
            .render_interruptible(Time::from_ticks(ticks), block, || {
                cancelled.load(Ordering::Acquire)
            })
            .map_err(|_| Error::Cancelled)?;
        check_cancelled(cancelled)?;
        if block.iter().any(|sample| !sample.is_finite()) {
            return Err(Error::Nonfinite);
        }
    }
    // The mixer and its native readers are dropped before this result is returned.
    // Soft decode failures remain the existing mixer's logged/silent behavior.
    Ok(samples)
}

fn render_pair(request: RenderRequest, cancelled: &AtomicBool) -> Result<PreparedPair, Error> {
    let window = frame_window(&request.window, request.rate)?;
    check_cancelled(cancelled)?;
    let analysis = AudioAnalysis::new();
    let same_project = Arc::ptr_eq(&request.original, &request.aligned);
    let original = render_one(
        request.original,
        request.rate,
        &window,
        analysis.clone(),
        cancelled,
    )?;
    // A single-project review reuses the exact same mix, without opening a second
    // decoder pass. E20's distinct original/draft projects retain their old route.
    let aligned = if same_project {
        let mut copy = Vec::new();
        copy.try_reserve_exact(original.len())
            .map_err(|_| Error::Allocation)?;
        copy.extend_from_slice(&original);
        copy
    } else {
        render_one(request.aligned, request.rate, &window, analysis, cancelled)?
    };
    check_cancelled(cancelled)?;
    Ok(PreparedPair {
        original,
        aligned,
        rate: request.rate,
        frames: window.frames,
        window: window.window,
    })
}

pub(crate) struct RenderJob {
    cancelled: Arc<AtomicBool>,
    result: Receiver<Result<PreparedPair, Error>>,
    thread: Option<JoinHandle<()>>,
}

impl RenderJob {
    pub fn spawn(
        request: RenderRequest,
        repaint: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Self, Error> {
        frame_window(&request.window, request.rate)?;
        let cancelled = Arc::new(AtomicBool::new(false));
        let signal = cancelled.clone();
        let (send, result) = sync_channel(1);
        let thread = std::thread::Builder::new()
            .name("alignment-audition".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    render_pair(request, &signal)
                }))
                .unwrap_or(Err(Error::WorkerFailed));
                let _ = send.send(result);
                repaint();
            })
            .map_err(|_| Error::WorkerStart)?;
        Ok(Self {
            cancelled,
            result,
            thread: Some(thread),
        })
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// A result is available once only, after the owned worker has actually joined.
    /// Cancellation wins even if rendering completed just before the cancellation.
    pub fn try_finish(&mut self) -> Option<Result<PreparedPair, Error>> {
        if !self.is_finished() {
            return None;
        }
        let thread = self.thread.take()?;
        let joined = thread.join();
        let result = self.result.try_recv();
        Some(if self.cancelled.load(Ordering::Acquire) {
            Err(Error::Cancelled)
        } else if joined.is_err() {
            Err(Error::WorkerFailed)
        } else {
            result.unwrap_or(Err(Error::WorkerFailed))
        })
    }
}

impl Drop for RenderJob {
    fn drop(&mut self) {
        self.cancel();
        if let Some(thread) = self.thread.take() {
            // The controller normally retains cancellation until try_finish joins.
            // Shutdown never detaches; a native call may delay this final join.
            let _ = thread.join();
        }
    }
}

/// UI-owned output with no background producer and no device-opening side effect.
pub(crate) struct Output {
    output: AudioOutput,
    sink: AudioSink,
    pair: Option<Arc<PreparedPair>>,
    mode: Mode,
    queued: usize,
    played: usize,
    playing: bool,
}

impl Output {
    pub fn from_parts(output: AudioOutput, mut sink: AudioSink) -> Result<Self, Error> {
        output.set_paused(true);
        sink.clear();
        check_rate(output.sample_rate())?;
        if output.sample_rate() != sink.sample_rate() {
            return Err(Error::RateMismatch {
                expected: output.sample_rate(),
                actual: sink.sample_rate(),
            });
        }
        Ok(Self {
            output,
            sink,
            pair: None,
            mode: Mode::Original,
            queued: 0,
            played: 0,
            playing: false,
        })
    }

    pub fn sample_rate(&self) -> u32 {
        self.output.sample_rate()
    }

    /// The controller must verify the accepted source/document owner immediately
    /// before this call. A mode switch starts at the same prepared window anchor.
    pub fn start(&mut self, pair: Arc<PreparedPair>, mode: Mode) -> Result<(), Error> {
        self.stop();
        if pair.sample_rate() != self.sample_rate() {
            return Err(Error::RateMismatch {
                expected: self.sample_rate(),
                actual: pair.sample_rate(),
            });
        }
        self.pair = Some(pair);
        self.mode = mode;
        self.queued = 0;
        self.played = 0;
        self.playing = true;
        self.feed();
        self.output.set_paused(false);
        Ok(())
    }

    fn feed(&mut self) {
        let Some(pair) = &self.pair else {
            return;
        };
        self.queued += self.sink.push(&pair.samples(self.mode)[self.queued * 2..]);
    }

    /// Call from UI updates while true, with a bounded repaint request. Queuing the
    /// final frame is not completion: every frame must leave the sink first.
    pub fn update(&mut self) -> bool {
        if !self.playing {
            return false;
        }
        self.feed();
        self.played = self.played_frames();
        if self
            .pair
            .as_ref()
            .is_some_and(|pair| self.played >= pair.frame_count())
        {
            self.stop();
        }
        self.playing
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// Frames of this mode actually removed from the current sink, independent of
    /// absolute device counters and frames discarded at earlier mode switches.
    pub fn played_frames(&self) -> usize {
        if !self.playing {
            return self.played;
        }
        let buffered = usize::try_from(self.sink.buffered_frames()).unwrap_or(usize::MAX);
        self.queued.saturating_sub(buffered)
    }

    pub fn stop(&mut self) {
        self.output.set_paused(true);
        self.played = self.played_frames();
        self.sink.clear();
        self.playing = false;
        self.pair = None;
        self.queued = 0;
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests;
