//! A decoder thread for one video stream: seeks on request, decodes ahead while
//! playing and hands frames (premultiplied alpha) to the UI thread through a bounded
//! queue.
//!
//! Playing decodes every media frame in order, or, for clips faster than normal,
//! only the frames export shows ([`Pace`]): at the media times of the project's frames.
//! When even that is too slow, it falls back to keyframes.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, bounded, unbounded};
use ct_media::{FrameAt, Skip, VideoFrame};
use ct_model::{FrameRate, Time};

use crate::composition::SourceMap;
use crate::freeze_region::StillPatch;
use crate::preview_sources::decode::Decoder;
use crate::preview_sources::stills::PreviewStills;
use crate::preview_sources::{PreviewFailure, PreviewProxy};

/// Decoded frames buffered ahead of the playhead.
const QUEUE: usize = 6;
const IDLE_WAIT: Duration = Duration::from_millis(4);
/// Paced playback averages the decoding time of this many frames...
const BUDGET_FRAMES: usize = 8;
/// ...and shows keyframes only when it exceeds this share of a frame's duration.
const BUDGET_SHARE: f64 = 0.8;

pub type Repaint = Arc<dyn Fn() + Send + Sync>;

#[cfg(test)]
mod proxy_test_support;

pub struct QueuedFrame {
    pub generation: u64,
    /// Result of a seek: shown regardless of the clock.
    pub exact: bool,
    /// Media time from which on the frame is shown: its timestamp, or in paced
    /// playback the time it was decoded for (when export shows it).
    pub due: Time,
    pub frame: VideoFrame,
}

/// Paced playback: the worker decodes the media frames shown at the project's frames
/// `first`, `first + 1`, ... (the times export samples) instead of every media frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Pace {
    pub map: SourceMap,
    pub rate: FrameRate,
    pub first: i64,
}

impl Pace {
    /// Media time of the project's frame `index`.
    fn target(&self, index: i64) -> Time {
        self.map.at(self.rate.time_of_frame(index))
    }
}

enum Cmd {
    Seek {
        t: Time,
        generation: u64,
    },
    /// Plays every media frame, or the frames of the pace, from the position of the
    /// last seek or of the seek it carries. A seek and the play after it arrive
    /// together, so the worker never plays on with an older state in between.
    Play {
        from: Option<(Time, u64)>,
        pace: Option<Pace>,
    },
    Pause,
    MaxSize(Option<(u32, u32)>),
    Still(Option<StillPatch>),
    Quit,
}

pub struct VideoWorker {
    commands: Sender<Cmd>,
    frames: Option<Receiver<QueuedFrame>>,
    errors: Receiver<String>,
    proxy_failures: Receiver<PreviewFailure>,
    /// Set while paced playback shows keyframes only.
    keyframes: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl VideoWorker {
    pub fn spawn(path: PathBuf, stream: Option<usize>, repaint: Repaint) -> Self {
        Self::spawn_with_proxy(path, stream, None, repaint)
    }

    pub(crate) fn spawn_with_proxy(
        path: PathBuf,
        stream: Option<usize>,
        proxy: Option<PreviewProxy>,
        repaint: Repaint,
    ) -> Self {
        let (cmd_tx, cmd_rx) = unbounded();
        let (frames_tx, frames_rx) = bounded(QUEUE + 1);
        let (err_tx, err_rx) = unbounded();
        let (failure_tx, failure_rx) = bounded(1);
        let keyframes = Arc::new(AtomicBool::new(false));
        let worker = Worker {
            commands: cmd_rx,
            errors: err_tx,
            proxy_failures: proxy.as_ref().map(|_| failure_tx),
            keyframes: keyframes.clone(),
            repaint,
        };
        let thread = std::thread::Builder::new()
            .name("video-decoder".into())
            .spawn(move || run(path, stream, proxy, frames_tx, worker))
            .expect("spawning a video decoder thread");
        Self {
            commands: cmd_tx,
            frames: Some(frames_rx),
            errors: err_rx,
            proxy_failures: failure_rx,
            keyframes,
            thread: Some(thread),
        }
    }

    /// Whether paced playback fell back to keyframes (it then skips ahead on its own
    /// to stay with the clock).
    pub fn shows_keyframes(&self) -> bool {
        self.keyframes.load(Ordering::Relaxed)
    }

    pub fn seek(&self, t: Time, generation: u64) {
        let _ = self.commands.send(Cmd::Seek { t, generation });
    }

    /// Plays every media frame from the position of the last seek.
    pub fn play(&self) {
        let _ = self.commands.send(Cmd::Play {
            from: None,
            pace: None,
        });
    }

    /// Seeks to `t` (as [`Self::seek`]) and plays from there: every media frame, or the
    /// frames of `pace`. Playing the same mapping again (a resync) keeps the keyframe
    /// fallback.
    pub fn play_from(&self, t: Time, generation: u64, pace: Option<Pace>) {
        let _ = self.commands.send(Cmd::Play {
            from: Some((t, generation)),
            pace,
        });
    }

    pub fn pause(&self) {
        let _ = self.commands.send(Cmd::Pause);
    }

    pub fn set_max_size(&self, size: Option<(u32, u32)>) {
        let _ = self.commands.send(Cmd::MaxSize(size));
    }

    /// Pastes the frozen frame of a freeze region into every frame from now on.
    pub fn set_still(&self, patch: Option<StillPatch>) {
        let _ = self.commands.send(Cmd::Still(patch));
    }

    /// Next decoded frame, if one is waiting.
    pub fn try_recv(&self) -> Option<QueuedFrame> {
        self.frames.as_ref()?.try_recv().ok()
    }

    pub(crate) fn take_proxy_failure(&self) -> Option<PreviewFailure> {
        self.proxy_failures.try_recv().ok()
    }

    pub fn take_error(&self) -> Option<String> {
        self.errors.try_recv().ok()
    }

    /// Asks the thread to finish without waiting for it: closing the decoder and its
    /// threads can take a while. Dropping the worker waits for it, at once when
    /// [`Self::is_finished`].
    pub fn stop(&mut self) {
        let _ = self.commands.send(Cmd::Quit);
        // Unblock a thread waiting on a full queue.
        self.frames = None;
    }

    /// Whether the thread has finished.
    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }
}

impl Drop for VideoWorker {
    fn drop(&mut self) {
        self.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Decides when paced playback falls back to keyframes: when decoding a frame takes
/// longer than [`BUDGET_SHARE`] of a frame's duration on average over the last
/// [`BUDGET_FRAMES`]. A slow start counts as soon as its frames took longer than that
/// many may, so heavy media falls back before it is far behind.
struct Budget {
    costs: [Duration; BUDGET_FRAMES],
    count: usize,
    limit: Duration,
}

impl Budget {
    fn new(rate: FrameRate) -> Self {
        let frame = Duration::from_secs_f64(rate.frame_duration().as_seconds());
        Self {
            costs: [Duration::ZERO; BUDGET_FRAMES],
            count: 0,
            limit: frame.mul_f64(BUDGET_SHARE * BUDGET_FRAMES as f64),
        }
    }

    /// Records the decoding time of one frame; true when the average is over budget.
    fn exceeded(&mut self, cost: Duration) -> bool {
        self.costs[self.count % BUDGET_FRAMES] = cost;
        self.count += 1;
        self.costs.iter().sum::<Duration>() > self.limit
    }

    /// The decoding time of the last frames together.
    fn total(&self) -> Duration {
        self.costs.iter().sum()
    }
}

/// State of paced playback.
struct Paced {
    pace: Pace,
    /// Project frame to decode next.
    next: i64,
    /// Media time decoded last: when it stops advancing, the mapping is clamped at
    /// the start or the end of the media.
    last_target: Option<Time>,
    budget: Budget,
    started: Instant,
    /// Showing keyframes: how long the next one probably takes to decode (the last
    /// one's time; at first the time the last frames took together).
    lead: Duration,
}

impl Paced {
    fn new(pace: Pace) -> Self {
        Self {
            next: pace.first,
            last_target: None,
            budget: Budget::new(pace.rate),
            pace,
            started: Instant::now(),
            lead: Duration::ZERO,
        }
    }

    /// The project frame shown in `lead` from now (playback started with `first`).
    fn due(&self, lead: Duration) -> i64 {
        let elapsed = (self.started.elapsed() + lead).as_secs_f64();
        self.pace.first + (elapsed * self.pace.rate.as_f64()).ceil() as i64
    }
}

/// The queue to the player and what goes into each frame on the way.
struct Output {
    frames: Sender<QueuedFrame>,
    stills: PreviewStills,
    proxy_failures: Option<Sender<PreviewFailure>>,
    repaint: Repaint,
    patch: Option<StillPatch>,
    max_size: Option<(u32, u32)>,
    generation: u64,
    /// Timestamp of the frame sent last.
    sent: Option<Time>,
}

impl Output {
    /// Queues `frame` with the freeze region pasted in; false when the player is gone.
    fn send(&mut self, mut frame: VideoFrame, exact: bool, due: Time) -> bool {
        if let Some(patch) = &self.patch
            && let Err(reason) = self.stills.apply(&mut frame, patch, self.max_size)
        {
            if let Some(failures) = &self.proxy_failures {
                let _ = failures.try_send(PreviewFailure::Freeze(reason));
                (self.repaint)();
            }
            return false;
        }
        self.sent = Some(frame.pts);
        self.frames
            .send(QueuedFrame {
                generation: self.generation,
                exact,
                due,
                frame,
            })
            .is_ok()
    }
}

/// The worker thread's ends of the channels to the player.
struct Worker {
    commands: Receiver<Cmd>,
    errors: Sender<String>,
    proxy_failures: Option<Sender<PreviewFailure>>,
    keyframes: Arc<AtomicBool>,
    repaint: Repaint,
}

fn run(
    path: PathBuf,
    stream: Option<usize>,
    proxy: Option<PreviewProxy>,
    frames: Sender<QueuedFrame>,
    worker: Worker,
) {
    let Worker {
        commands,
        errors,
        proxy_failures,
        keyframes,
        repaint,
    } = worker;
    // Declared before both native decoder owners: the lease is released last.
    let _lease = proxy.clone();
    let fail_proxy = |reason| {
        if let Some(failures) = &proxy_failures {
            let _ = failures.try_send(reason);
            repaint();
            true
        } else {
            false
        }
    };
    let mut decoder = match Decoder::open(&path, stream, proxy.as_ref()) {
        Ok(mut d) => {
            d.set_premultiplied(true);
            d
        }
        Err(err) => {
            if !fail_proxy(PreviewFailure::Open(err.clone())) {
                let _ = errors.send(err);
                repaint();
            }
            return;
        }
    };
    let mut out = Output {
        frames,
        stills: PreviewStills::new(path, stream, proxy),
        proxy_failures: proxy_failures.clone(),
        repaint: repaint.clone(),
        patch: None,
        max_size: None,
        generation: 0,
        sent: None,
    };
    let mut playing = false;
    let mut paced: Option<Paced> = None;
    let mut eof = false;
    loop {
        let busy = playing && !eof && out.frames.len() < QUEUE;
        // Gather pending commands; consecutive seeks collapse into the last one.
        let mut pending = Vec::new();
        if busy {
            pending.extend(commands.try_iter());
        } else {
            match commands.recv_timeout(IDLE_WAIT) {
                Ok(cmd) => {
                    pending.push(cmd);
                    pending.extend(commands.try_iter());
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        let mut seek = None;
        for cmd in pending {
            match cmd {
                Cmd::Seek { t, generation: g } => seek = Some((t, g)),
                Cmd::Play { from, pace } => {
                    // Playing the same mapping again is a resync after falling behind:
                    // it keeps showing keyframes if it did.
                    let resync = pace.is_some()
                        && paced.as_ref().map(|p| &p.pace.map) == pace.as_ref().map(|p| &p.map);
                    if !resync {
                        decoder.set_skip(Skip::None);
                    }
                    seek = from.or(seek);
                    playing = true;
                    eof = false;
                    paced = pace.map(Paced::new);
                }
                Cmd::Pause => {
                    playing = false;
                    paced = None;
                    decoder.set_skip(Skip::None);
                }
                Cmd::MaxSize(size) => {
                    decoder.set_max_output_size(size);
                    out.max_size = size;
                }
                Cmd::Still(patch) => out.patch = patch,
                Cmd::Quit => return,
            }
        }
        keyframes.store(decoder.skip() == Skip::NonKey, Ordering::Relaxed);
        if let Some((t, generation)) = seek {
            out.generation = generation;
            eof = false;
            match decoder.frame_at(t) {
                Ok(Some(frame)) => {
                    if !out.send(frame, true, t) {
                        return;
                    }
                    repaint();
                }
                Ok(None) => eof = true,
                Err(err) => {
                    if fail_proxy(PreviewFailure::Decode(err.clone())) {
                        return;
                    }
                    log::warn!("seek failed: {err}");
                }
            }
        }
        if !(playing && !eof && out.frames.len() < QUEUE) {
            continue;
        }
        let Some(paced) = &mut paced else {
            match decoder.next_frame() {
                Ok(Some(frame)) => {
                    let due = frame.pts;
                    if !out.send(frame, false, due) {
                        return;
                    }
                }
                Ok(None) => eof = true,
                Err(err) => {
                    if fail_proxy(PreviewFailure::Decode(err.clone())) {
                        return;
                    }
                    log::warn!("video decoding stopped: {err}");
                    eof = true;
                }
            }
            continue;
        };
        let keyframes_only = decoder.skip() == Skip::NonKey;
        if keyframes_only {
            // Decoding cannot keep up: skip what is due before a keyframe could be
            // decoded and show that frame's keyframe when it is due.
            paced.next = paced.next.max(paced.due(paced.lead));
        }
        let target = paced.pace.target(paced.next);
        if paced.last_target == Some(target) {
            // Clamped: at the end of the media nothing new comes. Before its start (a
            // clip coming in with a transition) the picture stays until the mapping
            // moves on.
            if target >= paced.pace.map.upper() {
                eof = true;
            } else {
                paced.next += 1;
            }
            continue;
        }
        let started = Instant::now();
        match decoder.frame_at_or_same(target, out.sent) {
            // Keyframes may be older than the frame shown last; never step back.
            Ok(Some(FrameAt::New(frame))) if out.sent.is_some_and(|sent| frame.pts < sent) => {}
            Ok(Some(FrameAt::New(frame))) => {
                if keyframes_only {
                    paced.lead = started.elapsed();
                }
                if !out.send(frame, false, target) {
                    return;
                }
            }
            Ok(Some(FrameAt::Same)) => {}
            Ok(None) => eof = true,
            Err(err) => {
                if fail_proxy(PreviewFailure::Decode(err.clone())) {
                    return;
                }
                log::warn!("video decoding stopped: {err}");
                eof = true;
            }
        }
        eof |= decoder.is_exhausted();
        paced.next += 1;
        paced.last_target = Some(target);
        if paced.budget.exceeded(started.elapsed()) && decoder.skip() == Skip::None {
            // Too slow to decode every frame in time: show keyframes instead of
            // falling behind. Decoding starts over at the next frame's keyframe.
            decoder.set_skip(Skip::NonKey);
            keyframes.store(true, Ordering::Relaxed);
            paced.lead = paced.budget.total();
        }
    }
}

#[cfg(test)]
impl VideoWorker {
    /// A worker without media whose thread, once asked to quit, waits until `release`
    /// gets a message or is dropped (at most ten seconds), then takes `closing` to
    /// finish (as a decoder closing its threads can) and sets `closed`.
    pub(crate) fn closing_slowly(
        release: Receiver<()>,
        closing: Duration,
        closed: Arc<AtomicBool>,
    ) -> Self {
        let (cmd_tx, cmd_rx) = unbounded();
        let (_, frames_rx) = bounded(1);
        let (_, err_rx) = unbounded();
        let (_, failure_rx) = bounded(1);
        let thread = std::thread::spawn(move || {
            while !matches!(cmd_rx.recv(), Ok(Cmd::Quit) | Err(_)) {}
            let _ = release.recv_timeout(Duration::from_secs(10));
            std::thread::sleep(closing);
            closed.store(true, Ordering::SeqCst);
        });
        Self {
            commands: cmd_tx,
            frames: Some(frames_rx),
            errors: err_rx,
            proxy_failures: failure_rx,
            keyframes: Arc::new(AtomicBool::new(false)),
            thread: Some(thread),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_budget_is_an_average_over_the_last_frames() {
        let mut budget = Budget::new(FrameRate::FPS_25);
        let ms = Duration::from_millis;
        // 40 ms frames: the limit is 32 ms on average, 256 ms for eight. A slow start
        // tips it as soon as it took longer than eight frames may.
        assert!(!budget.exceeded(ms(100)));
        assert!(!budget.exceeded(ms(100)));
        assert!(budget.exceeded(ms(100)));
        let mut budget = Budget::new(FrameRate::FPS_25);
        for _ in 0..20 {
            assert!(!budget.exceeded(ms(30)));
        }
        // One slow frame does not tip it; a few do.
        assert!(!budget.exceeded(ms(40)));
        for _ in 0..5 {
            budget.exceeded(ms(40));
        }
        assert!(budget.exceeded(ms(40)));
        // Older frames drop out.
        for _ in 0..8 {
            budget.exceeded(ms(10));
        }
        assert!(!budget.exceeded(ms(10)));
    }
}
