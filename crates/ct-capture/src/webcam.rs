//! Webcam: a camera on a worker thread (live preview and recording), the choice of its
//! capture mode, and the encoder that writes its pictures into a file of their own next
//! to the screen recording.
//!
//! The device layer is the [`FrameSource`] trait: Media Foundation cameras on Windows
//! (`crate::mf`), synthetic pictures in tests. Everything above it (timestamps, pauses,
//! encoding) is the same for both.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, TryRecvError, TrySendError, bounded};
use ct_media::{InputFormat, MediaWriter, RateControl, VideoSettings, VideoStream};
use ct_model::media::stream_title;
use ct_model::{FrameRate, Time};

use crate::clock::RecordingClock;
use crate::encoders::{self, Quality};

#[cfg(any(windows, test))]
mod device_access;

/// How long [`Webcam::stop`] waits for the camera thread before leaving it to finish on
/// its own (a driver that hangs must not freeze the caller).
const STOP_WAIT: Duration = Duration::from_secs(1);
/// Pictures queued for the encoder; when it falls further behind, pictures are dropped
/// (the previous one stays on screen longer) instead of piling up in memory.
const QUEUE: usize = 8;
/// How often the encoder thread looks for the end of the recording while waiting.
const POLL: Duration = Duration::from_millis(20);
/// Modes tried when opening a camera, best first, before giving up.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const MAX_MODE_ATTEMPTS: usize = 4;
/// Rates above this gain nothing in a picture-in-picture and only cost CPU.
const MAX_USEFUL_FPS: f64 = 60.0;
/// The size aimed for when a camera states no current mode.
const FALLBACK_SIZE: (u32, u32) = (1280, 720);

/// A camera the system offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CameraDevice {
    /// Stable identifier used to open the camera (its device path).
    pub id: String,
    /// Name shown to the user.
    pub name: String,
}

/// How a camera mode delivers its pixels (before any conversion).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraFormat {
    Nv12,
    Yuy2,
    Mjpeg,
    Rgb,
    Other,
}

impl CameraFormat {
    /// Preference among modes of the same size and rate: formats that need no decoding
    /// first, compressed and unknown ones last.
    fn cost(self) -> u8 {
        match self {
            CameraFormat::Nv12 => 0,
            CameraFormat::Yuy2 | CameraFormat::Rgb => 1,
            CameraFormat::Mjpeg => 2,
            CameraFormat::Other => 3,
        }
    }
}

/// One capture mode of a camera.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CameraMode {
    pub width: u32,
    pub height: u32,
    /// Pictures per second as the device states them.
    pub rate: FrameRate,
    pub format: CameraFormat,
}

/// The resolution the user asked for; the camera uses its closest mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CameraResolution {
    /// What suits a picture-in-picture: Full HD where the camera has it, else HD, else
    /// whatever the camera is set to; 30 pictures per second where it offers them.
    #[default]
    Automatic,
    /// Whatever the camera is set to.
    Default,
    Size {
        width: u32,
        height: u32,
    },
}

/// Sizes [`CameraResolution::Automatic`] looks for, best first.
const AUTOMATIC_SIZES: [(u32, u32); 2] = [(1920, 1080), (1280, 720)];
/// The rate [`CameraResolution::Automatic`] prefers: smooth enough for a face, half the
/// work of 60.
const AUTOMATIC_FPS: f64 = 30.0;
/// Rates below this look jerky; [`CameraResolution::Automatic`] takes them last.
const SMOOTH_FPS: f64 = 23.9;

/// Indices of the `modes` worth trying for `request`, best first: the exact or nearest
/// size (for [`CameraResolution::Default`] the device's `current` mode itself), then the
/// highest rate up to 60 fps, then the format that is cheapest to convert.
/// [`CameraResolution::Automatic`] aims for the first of [`AUTOMATIC_SIZES`] the camera
/// has (else its current mode) and prefers rates near 30 fps.
pub fn rank_modes(
    modes: &[CameraMode],
    current: Option<usize>,
    request: CameraResolution,
) -> Vec<usize> {
    let current = current.filter(|&i| i < modes.len());
    let current_size = || {
        current
            .map(|i| (modes[i].width, modes[i].height))
            .unwrap_or(FALLBACK_SIZE)
    };
    let automatic_size = || {
        AUTOMATIC_SIZES
            .into_iter()
            .find(|&size| modes.iter().any(|m| (m.width, m.height) == size))
    };
    let (target, from_current) = match request {
        CameraResolution::Size { width, height } => ((width, height), false),
        CameraResolution::Default => (current_size(), true),
        CameraResolution::Automatic => match automatic_size() {
            Some(size) => (size, false),
            None => (current_size(), true),
        },
    };
    let key = |i: usize| {
        let m = &modes[i];
        let is_current = from_current && Some(i) == current;
        let distance = m.width.abs_diff(target.0) + m.height.abs_diff(target.1);
        let fps = m.rate.as_f64();
        let rate = if request != CameraResolution::Automatic {
            // The faster the better, up to 60.
            -(fps.min(MAX_USEFUL_FPS) * 1000.0) as i64
        } else if fps >= SMOOTH_FPS {
            // Smooth rates first, the nearer 30 the better.
            ((fps - AUTOMATIC_FPS).abs() * 1000.0) as i64
        } else {
            // Then the faster of the jerky ones.
            1_000_000 - (fps * 1000.0) as i64
        };
        (!is_current, distance, rate, m.format.cost(), i)
    };
    let mut order: Vec<usize> = (0..modes.len()).collect();
    order.sort_by_key(|&i| key(i));
    order
}

/// The distinct sizes among `modes`, each with its best rate, largest first (for a
/// resolution picker).
pub fn resolutions(modes: &[CameraMode]) -> Vec<CameraMode> {
    let mut sizes: Vec<CameraMode> = Vec::new();
    for mode in modes {
        match sizes
            .iter_mut()
            .find(|m| (m.width, m.height) == (mode.width, mode.height))
        {
            Some(known) if known.rate.as_f64() < mode.rate.as_f64() => *known = *mode,
            Some(_) => {}
            None => sizes.push(*mode),
        }
    }
    sizes.sort_by_key(|m| std::cmp::Reverse((m.width as u64 * m.height as u64, m.width)));
    sizes
}

/// The rate of the webcam file for a camera rate: the nearest common rate. Cameras
/// state rates like 10000000/333333; the file gets 30.
pub fn standard_rate(rate: FrameRate) -> FrameRate {
    const COMMON: [FrameRate; 14] = [
        FrameRate::new(5, 1),
        FrameRate::new(15, 2),
        FrameRate::new(10, 1),
        FrameRate::new(12, 1),
        FrameRate::new(15, 1),
        FrameRate::new(20, 1),
        FrameRate::FPS_23_976,
        FrameRate::FPS_24,
        FrameRate::FPS_25,
        FrameRate::FPS_29_97,
        FrameRate::FPS_30,
        FrameRate::FPS_50,
        FrameRate::FPS_59_94,
        FrameRate::FPS_60,
    ];
    let fps = rate.as_f64();
    let off = |r: &FrameRate| (r.as_f64() - fps).abs() / fps;
    match COMMON.iter().min_by(|a, b| off(a).total_cmp(&off(b))) {
        Some(nearest) if off(nearest) < 0.03 => *nearest,
        _ => FrameRate::new(fps.round().clamp(1.0, 240.0) as u32, 1),
    }
}

/// One camera picture: BGRA with opaque alpha, tightly packed, top row first.
#[derive(Clone)]
pub struct CameraFrame {
    pub bgra: Arc<Vec<u8>>,
    pub width: u32,
    pub height: u32,
    /// When the picture arrived from the device; the recording clock turns it into
    /// recording time, like the arrival of audio blocks.
    pub captured: Instant,
    /// Counts the pictures of one camera session, so a preview can tell a new picture
    /// from the one it already shows.
    pub sequence: u64,
}

impl CameraFrame {
    /// A small RGBA copy for previews, at most `max_width` pixels wide (every n-th
    /// pixel, which is plenty for a thumbnail and cheap enough for every picture).
    pub fn thumbnail_rgba(&self, max_width: u32) -> ([usize; 2], Vec<u8>) {
        let step = self.width.div_ceil(max_width.max(1)).max(1) as usize;
        let (w, h) = (self.width as usize / step, self.height as usize / step);
        let mut rgba = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            let row = y * step * self.width as usize;
            for x in 0..w {
                let i = (row + x * step) * 4;
                match self.bgra.get(i..i + 4) {
                    Some(&[b, g, r, _]) => rgba.extend_from_slice(&[r, g, b, 255]),
                    _ => rgba.extend_from_slice(&[0, 0, 0, 255]),
                }
            }
        }
        ([w, h], rgba)
    }
}

/// Why a camera or its recording stopped. The texts are for logs; the user interface
/// words the expected cases itself.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum WebcamError {
    #[error("camera not found")]
    NotFound,
    /// The camera went away while it was in use (unplugged).
    #[error("the camera was disconnected")]
    Disconnected,
    /// The recording ended before the camera delivered a picture.
    #[error("the camera delivered no picture")]
    NoPicture,
    /// The camera ended its pictures without saying why.
    #[error("the camera stopped delivering pictures")]
    Stopped,
    /// None of the camera's picture formats can be converted for recording.
    #[error("the camera offers no usable picture format")]
    Unsupported,
    /// The camera flagged an error without a system reason, or delivered a broken
    /// picture.
    #[error("the camera reported an error")]
    Faulty,
    /// The system's camera support cannot be used (on Windows: Media Foundation is
    /// missing). The text tells the details, for logs.
    #[error("camera support unavailable: {0}")]
    Unavailable(String),
    /// The encoder thread ended without a result.
    #[error("the webcam encoder stopped")]
    EncoderStopped,
    /// What the system reported.
    #[error("camera: {0}")]
    Device(String),
    /// What the encoder reported.
    #[error("webcam encoder: {0}")]
    Encoder(String),
}

/// Where camera pictures come from: a device, or a synthetic source in tests. A source
/// lives on the camera thread that opened it.
pub trait FrameSource {
    /// The mode the pictures are delivered in.
    fn mode(&self) -> CameraMode;

    /// Every mode the device offers (for a resolution picker).
    fn modes(&self) -> Vec<CameraMode> {
        vec![self.mode()]
    }

    /// Waits for the next picture. `Ok(None)` when none came for a while (the caller
    /// checks whether to stop and asks again); an error ends the session. The wait
    /// must be short (a fraction of a second), or a camera that sends nothing could
    /// not be stopped.
    fn next_frame(&mut self) -> Result<Option<CameraFrame>, WebcamError>;
}

/// What a camera is doing.
#[derive(Debug, Clone, PartialEq)]
pub enum CameraState {
    Opening,
    Running {
        mode: CameraMode,
        modes: Vec<CameraMode>,
    },
    Failed(WebcamError),
    Stopped,
}

struct Shared {
    state: Mutex<CameraState>,
    latest: Mutex<Option<CameraFrame>>,
    /// Receives every picture while a recording takes them.
    subscriber: Mutex<Option<Sender<CameraFrame>>>,
    stop: AtomicBool,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, CameraState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn subscriber(&self) -> MutexGuard<'_, Option<Sender<CameraFrame>>> {
        self.subscriber.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn set_latest(&self, frame: CameraFrame) {
        *self.latest.lock().unwrap_or_else(|e| e.into_inner()) = Some(frame);
    }

    fn latest(&self) -> Option<CameraFrame> {
        self.latest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Why the camera stopped delivering pictures, if it did not stop on request.
    fn failure(&self) -> Option<WebcamError> {
        match &*self.state() {
            CameraState::Failed(err) => Some(err.clone()),
            _ => None,
        }
    }

    /// Why the camera stopped, once its pictures ended for a subscriber: what it
    /// reported, else that it stopped.
    fn why_stopped(&self) -> WebcamError {
        // The camera thread lets go of the subscriber and sets its final state under
        // the subscriber's lock: once that lock is free, the state tells.
        drop(self.subscriber());
        self.failure().unwrap_or(WebcamError::Stopped)
    }
}

/// A camera delivering pictures on a thread of its own, released when this is dropped.
pub struct Webcam {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Webcam {
    /// Opens camera `device` (a [`CameraDevice::id`]) in the mode closest to
    /// `resolution`. Opening takes a moment and happens on the camera thread, so this
    /// returns at once; [`Webcam::state`] tells how it went.
    #[cfg(windows)]
    pub fn open(device: &str, resolution: CameraResolution) -> Self {
        let source_device = device.to_owned();
        Self::from_device_source(device, move || {
            crate::mf::open(&source_device, resolution).map(|c| Box::new(c) as Box<dyn FrameSource>)
        })
    }

    #[cfg(any(windows, test))]
    fn from_device_source(
        device: &str,
        open: impl FnOnce() -> Result<Box<dyn FrameSource>, WebcamError> + Send + 'static,
    ) -> Self {
        let device = device.to_owned();
        Self::from_worker(move |shared| {
            if !device_access::run(&device, &shared.stop, || run(open, shared)) {
                end_session(shared, None);
            }
        })
    }

    /// A camera whose pictures come from the source `open` creates on the camera thread.
    pub fn from_source(
        open: impl FnOnce() -> Result<Box<dyn FrameSource>, WebcamError> + Send + 'static,
    ) -> Self {
        Self::from_worker(move |shared| run(open, shared))
    }

    fn from_worker(work: impl FnOnce(&Shared) + Send + 'static) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::new(CameraState::Opening),
            latest: Mutex::new(None),
            subscriber: Mutex::new(None),
            stop: AtomicBool::new(false),
        });
        let thread = {
            let shared = shared.clone();
            std::thread::Builder::new()
                .name("webcam".into())
                .spawn(move || {
                    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&shared)))
                        .is_err()
                    {
                        log::warn!("camera source worker panicked");
                        end_session(&shared, Some(WebcamError::Faulty));
                    }
                })
        };
        let thread = match thread {
            Ok(thread) => Some(thread),
            Err(err) => {
                *shared.state() = CameraState::Failed(WebcamError::Device(err.to_string()));
                None
            }
        };
        Self { shared, thread }
    }

    pub fn state(&self) -> CameraState {
        self.shared.state().clone()
    }

    /// The most recent picture (for a live preview).
    pub fn latest(&self) -> Option<CameraFrame> {
        self.shared.latest()
    }

    /// Sends every picture from now on to the returned receiver, which disconnects when
    /// the camera stops. A new call replaces the previous receiver.
    pub(crate) fn subscribe(&self) -> Receiver<CameraFrame> {
        let (tx, rx) = bounded(QUEUE);
        // The camera thread ends its session under this lock, so a camera that has
        // stopped never gets a subscriber that nobody would disconnect.
        let mut subscriber = self.shared.subscriber();
        if matches!(
            *self.shared.state(),
            CameraState::Opening | CameraState::Running { .. }
        ) {
            *subscriber = Some(tx);
        }
        rx
    }

    /// Requests that the camera stop, without waiting for its source thread.
    ///
    /// The source is still released on the thread that opened it, once any current
    /// driver call returns. A driver that never returns can keep that source alive.
    /// Use this only when ownership is abandoned and waiting on the caller is unsafe;
    /// ordinary recording finalization should retain its existing shutdown path.
    pub fn stop_without_waiting(mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        // Detaching leaves the source on its existing owner thread. The subsequent
        // Webcam Drop sees no JoinHandle and therefore does not wait for the driver.
        drop(self.thread.take());
    }

    /// Releases the camera. Waits briefly for the camera thread; a driver that does not
    /// return is left to finish on its own.
    pub fn stop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        let Some(thread) = self.thread.take() else {
            return;
        };
        let start = Instant::now();
        while !thread.is_finished() && start.elapsed() < STOP_WAIT {
            std::thread::sleep(Duration::from_millis(2));
        }
        if thread.is_finished() {
            let _ = thread.join();
        } else {
            log::warn!("the camera does not respond; it is released once its driver returns");
        }
    }
}

impl Drop for Webcam {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The camera thread: opens the source, then hands out pictures until stopped.
fn run(open: impl FnOnce() -> Result<Box<dyn FrameSource>, WebcamError>, shared: &Shared) {
    let mut source = match open() {
        Ok(source) => source,
        Err(err) => {
            log::warn!("cannot open the camera: {err}");
            end_session(shared, Some(err));
            return;
        }
    };
    *shared.state() = CameraState::Running {
        mode: source.mode(),
        modes: source.modes(),
    };
    let mut sequence = 0;
    let mut failure = None;
    while !shared.stop.load(Ordering::Relaxed) {
        match source.next_frame() {
            Ok(Some(mut frame)) => {
                sequence += 1;
                frame.sequence = sequence;
                shared.set_latest(frame.clone());
                let mut subscriber = shared.subscriber();
                if let Some(tx) = subscriber.as_ref() {
                    match tx.try_send(frame) {
                        Ok(()) => {}
                        Err(TrySendError::Full(_)) => log::debug!("webcam encoder behind"),
                        Err(TrySendError::Disconnected(_)) => *subscriber = None,
                    }
                }
            }
            Ok(None) => {}
            Err(err) => {
                log::warn!("the camera stopped: {err}");
                failure = Some(err);
                break;
            }
        }
    }
    // Releases the device before anyone is told that the camera stopped.
    drop(source);
    end_session(shared, failure);
}

/// Sets the final state and disconnects the subscriber (under its lock, see
/// [`Webcam::subscribe`]).
fn end_session(shared: &Shared, failure: Option<WebcamError>) {
    let mut subscriber = shared.subscriber();
    *subscriber = None;
    *shared.state() = match failure {
        Some(err) => CameraState::Failed(err),
        None => CameraState::Stopped,
    };
}

/// What a webcam recording produced.
#[derive(Debug, Clone, PartialEq)]
pub struct WebcamRecording {
    /// The finished file; `None` when the camera delivered no picture (no file is left
    /// then).
    pub path: Option<PathBuf>,
    /// Pictures encoded.
    pub frames: u64,
    /// Why the camera or its encoder stopped early, if it did. What was recorded until
    /// then stays in `path`.
    pub error: Option<WebcamError>,
}

/// Records a camera's pictures into a file of its own, timed by the recording clock.
/// Failures stay here: they never stop the screen recording.
pub struct WebcamRecorder {
    camera: Webcam,
    /// Carries the recording's end time; dropping it ends the recording at once.
    end: Option<Sender<Time>>,
    thread: Option<JoinHandle<WebcamRecording>>,
    /// Disconnects once the encoder thread has opened the file or found that it has to
    /// wait for the first picture to do so.
    ready: Option<Receiver<()>>,
    /// The encoder's error, as soon as there is one.
    error: Arc<Mutex<Option<WebcamError>>>,
    output: PathBuf,
}

impl WebcamRecorder {
    /// Starts recording `camera` into `output` (Matroska, H.264; hardware encoding when
    /// `hardware` is set and available). When the camera already shows pictures (a
    /// preview), the file is opened at once, so it is ready before the recording needs
    /// it (see [`WebcamRecorder::wait_until_ready`]); otherwise with the first picture.
    pub fn start(camera: Webcam, clock: RecordingClock, output: PathBuf, hardware: bool) -> Self {
        let frames = camera.subscribe();
        let (end_tx, end_rx) = bounded(1);
        let (ready_tx, ready_rx) = bounded::<()>(0);
        let error = Arc::new(Mutex::new(None));
        let thread = {
            let (shared, error, output) = (camera.shared.clone(), error.clone(), output.clone());
            std::thread::Builder::new()
                .name("webcam-encoder".into())
                .spawn(move || {
                    let target = Target {
                        output: &output,
                        hardware,
                        camera: &shared,
                        error: &error,
                    };
                    record(frames, end_rx, &clock, &target, ready_tx)
                })
        };
        let thread = match thread {
            Ok(thread) => Some(thread),
            Err(err) => {
                *error.lock().unwrap_or_else(|e| e.into_inner()) =
                    Some(WebcamError::Encoder(err.to_string()));
                None
            }
        };
        Self {
            camera,
            end: Some(end_tx),
            thread,
            ready: Some(ready_rx),
            error,
            output,
        }
    }

    /// Waits up to `timeout` until the file is open, or known to open only with the
    /// first picture. Opening an encoder takes a moment, and pictures that arrive
    /// meanwhile are lost: a recording clock that starts only after this returns loses
    /// none. Whether it got ready in time.
    pub fn wait_until_ready(&mut self, timeout: Duration) -> bool {
        match self.ready.take() {
            Some(ready) => !matches!(ready.recv_timeout(timeout), Err(RecvTimeoutError::Timeout)),
            None => true,
        }
    }

    /// The file being written.
    pub fn output(&self) -> &Path {
        &self.output
    }

    /// Why the webcam is not recording (the camera or the encoder failed), while the
    /// recording runs.
    pub fn error(&self) -> Option<WebcamError> {
        let own = self.error.lock().unwrap_or_else(|e| e.into_inner()).clone();
        own.or_else(|| self.camera.shared.failure())
    }

    /// The camera's state (opening, running, failed).
    pub fn camera_state(&self) -> CameraState {
        self.camera.state()
    }

    /// Sets the end of the recording to `end` (recording time) without waiting: the
    /// encoder finishes the file in the background, and [`WebcamRecorder::stop`] then
    /// waits for it. So whatever else is recorded can stop at the same moment.
    pub fn end_at(&mut self, end: Time) {
        if let Some(tx) = self.end.take() {
            let _ = tx.send(end);
        }
    }

    /// Finishes the file at `end` (recording time; ignored after
    /// [`WebcamRecorder::end_at`]): the last picture stays until then, so the webcam
    /// clip is as long as the screen recording.
    pub fn stop(mut self, end: Time) -> WebcamRecording {
        self.end_at(end);
        self.finish()
    }

    /// Stops at once and removes nothing: returns the file written so far, if any, for
    /// the caller to dispose of together with the rest of the recording.
    pub fn discard(mut self) -> Option<PathBuf> {
        self.end = None;
        self.finish().path
    }

    fn finish(&mut self) -> WebcamRecording {
        let result = match self.thread.take().map(JoinHandle::join) {
            Some(Ok(result)) => result,
            Some(Err(_)) | None => WebcamRecording {
                // Whatever was written is kept: a crashed encoder leaves a readable file.
                path: self.output.exists().then(|| self.output.clone()),
                frames: 0,
                error: Some(self.error().unwrap_or(WebcamError::EncoderStopped)),
            },
        };
        self.camera.stop();
        result
    }
}

impl Drop for WebcamRecorder {
    fn drop(&mut self) {
        if self.thread.is_some() {
            self.end = None;
            let _ = self.finish();
        }
    }
}

/// Where and how the encoder thread writes.
struct Target<'a> {
    output: &'a Path,
    hardware: bool,
    camera: &'a Shared,
    error: &'a Mutex<Option<WebcamError>>,
}

impl Target<'_> {
    fn fail(&self, err: WebcamError) -> WebcamError {
        log::warn!("webcam recording stopped: {err}");
        *self.error.lock().unwrap_or_else(|e| e.into_inner()) = Some(err.clone());
        err
    }

    /// The rate of the file: the camera's, as a common rate.
    fn rate(&self) -> FrameRate {
        match &*self.camera.state() {
            CameraState::Running { mode, .. } => standard_rate(mode.rate),
            _ => FrameRate::FPS_30,
        }
    }

    fn create_file(&self, first: &CameraFrame) -> Result<WebcamFile, WebcamError> {
        WebcamFile::create(self.output, first, self.rate(), self.hardware)
    }
}

/// The encoder thread: writes pictures as they come until the end time arrives (or the
/// sender is dropped, which discards). `ready` is dropped once the file is open, or
/// when it has to wait for the camera's first picture.
fn record(
    frames: Receiver<CameraFrame>,
    end: Receiver<Time>,
    clock: &RecordingClock,
    target: &Target,
    ready: Sender<()>,
) -> WebcamRecording {
    let mut failure: Option<WebcamError> = None;
    // A camera that already shows pictures tells the size: the file is opened now,
    // before the recording needs it.
    let mut file = target
        .camera
        .latest()
        .and_then(|picture| match target.create_file(&picture) {
            Ok(file) => Some(file),
            Err(err) => {
                failure = Some(target.fail(err));
                None
            }
        });
    drop(ready);
    let mut live = true;
    let end = loop {
        match end.try_recv() {
            Ok(t) => break Some(t),
            Err(TryRecvError::Disconnected) => break None,
            Err(TryRecvError::Empty) => {}
        }
        if !live || failure.is_some() {
            // Nothing more to record: wait for the recording to end.
            break end.recv().ok();
        }
        match frames.recv_timeout(POLL) {
            Ok(frame) => {
                if let Err(err) = add_frame(&mut file, &frame, clock, target) {
                    failure = Some(target.fail(err));
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => live = false,
        }
    };
    // Pictures taken before the end that are still queued belong to the recording. A
    // camera that has stopped by now is noticed here too, however late this thread got
    // to look (the end may have arrived before it ever did).
    if let Some(end) = end
        && failure.is_none()
    {
        loop {
            match frames.try_recv() {
                Ok(frame) => {
                    if clock.at(frame.captured).is_some_and(|t| t < end)
                        && let Err(err) = add_frame(&mut file, &frame, clock, target)
                    {
                        failure = Some(target.fail(err));
                        break;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    live = false;
                    break;
                }
            }
        }
    }
    // The camera may have stopped since the loop last looked at its pictures (the end
    // comes first when this thread started late): they tell. Those still queued are
    // not recorded (those taken before the end were above).
    if live && end.is_some() {
        live = loop {
            match frames.try_recv() {
                Ok(_) => {}
                Err(TryRecvError::Empty) => break true,
                Err(TryRecvError::Disconnected) => break false,
            }
        };
    }
    // A discarded recording needs no reason.
    let camera_failure = (!live && end.is_some()).then(|| target.camera.why_stopped());
    // A file opened ahead that got no picture is no recording.
    if let Some(empty) = file.take_if(|file| file.frames == 0) {
        let _ = empty.finish();
        let _ = std::fs::remove_file(target.output);
    }
    let Some(mut file) = file else {
        let error = failure
            .or(camera_failure)
            .or_else(|| end.map(|_| WebcamError::NoPicture));
        return WebcamRecording {
            path: None,
            frames: 0,
            error,
        };
    };
    // A camera that failed keeps its last picture only as long as it delivered it.
    if let Some(end) = end
        && live
        && failure.is_none()
        && let Err(err) = file.hold_until(end)
    {
        failure = Some(target.fail(err));
    }
    let frames = file.frames;
    if let Err(err) = file.finish() {
        failure = failure.or_else(|| Some(target.fail(err)));
    }
    WebcamRecording {
        path: Some(target.output.to_owned()),
        frames,
        error: failure.or(camera_failure),
    }
}

/// Writes one picture, creating the file with it when it is not open yet. Pictures
/// taken during a pause are left out.
fn add_frame(
    file: &mut Option<WebcamFile>,
    frame: &CameraFrame,
    clock: &RecordingClock,
    target: &Target,
) -> Result<(), WebcamError> {
    let Some(t) = clock.at(frame.captured) else {
        return Ok(());
    };
    let file = match file {
        Some(file) => file,
        None => file.insert(target.create_file(frame)?),
    };
    file.add(frame, t)
}

/// The webcam file being written: pictures at their recording time on a constant rate
/// grid; a picture stays on screen until the next one.
struct WebcamFile {
    writer: MediaWriter,
    rate: FrameRate,
    /// Index of the next frame slot.
    next: i64,
    frames: u64,
    last: CameraFrame,
}

/// Quality of the webcam file on each encoder's scale.
const QUALITY: Quality = Quality {
    hardware: 21,
    software: 20,
};

impl WebcamFile {
    /// Opens the file for pictures the size of `first`, which also stands in as the
    /// last picture until one is written.
    fn create(
        output: &Path,
        first: &CameraFrame,
        rate: FrameRate,
        hardware: bool,
    ) -> Result<Self, WebcamError> {
        if let Some(dir) = output.parent() {
            std::fs::create_dir_all(dir).map_err(|e| WebcamError::Encoder(e.to_string()))?;
        }
        let video = VideoStream {
            settings: VideoSettings {
                // Filled in for each encoder tried.
                encoder: String::new(),
                width: first.width,
                height: first.height,
                frame_rate: rate,
                rate: RateControl::Quality(QUALITY.software),
                keyframe_interval: Some(rate.nominal_fps() * 2),
                preset: None,
            },
            title: Some(stream_title::WEBCAM.into()),
            input: InputFormat::Bgra,
        };
        let writer = encoders::create_writer(output, &video, &[], hardware, QUALITY)
            .map_err(|e| WebcamError::Encoder(e.to_string()))?;
        Ok(Self {
            writer,
            rate,
            next: 0,
            frames: 0,
            last: first.clone(),
        })
    }

    /// Writes `frame`, taken at recording time `t`, into its slot. The first picture
    /// also covers the time before it arrived (a camera takes a moment to start), so the
    /// file begins with the recording.
    fn add(&mut self, frame: &CameraFrame, t: Time) -> Result<(), WebcamError> {
        // Rounded to the nearest slot, so jitter in delivery does not drop pictures.
        let due = self.rate.frame_at(t + self.rate.frame_duration() / 2);
        if self.frames > 0 {
            if due < self.next {
                // The camera is faster than the file's rate.
                return Ok(());
            }
            if due > self.next {
                self.writer.skip_video_frames(0, (due - self.next) as u64);
                self.next = due;
            }
        }
        self.write(frame)
    }

    fn write(&mut self, frame: &CameraFrame) -> Result<(), WebcamError> {
        self.writer
            .write_video_to(0, &frame.bgra, frame.width, frame.height)
            .map_err(|e| WebcamError::Encoder(e.to_string()))?;
        self.next += 1;
        self.frames += 1;
        self.last = frame.clone();
        Ok(())
    }

    /// Repeats the last picture in the last slot before `end`, so the file lasts until
    /// the end of the recording.
    fn hold_until(&mut self, end: Time) -> Result<(), WebcamError> {
        let slots = self.rate.frame_at(end + self.rate.frame_duration() / 2);
        if slots - 1 > self.next {
            self.writer
                .skip_video_frames(0, (slots - 1 - self.next) as u64);
            self.next = slots - 1;
        }
        if slots > self.next {
            let last = self.last.clone();
            self.write(&last)?;
        }
        Ok(())
    }

    fn finish(self) -> Result<(), WebcamError> {
        self.writer
            .finish()
            .map_err(|e| WebcamError::Encoder(e.to_string()))
    }
}

/// The webcam file that belongs to the screen recording `output`:
/// `Recording 1.mkv` → `Recording 1.webcam.mkv`.
pub fn webcam_path(output: &Path) -> PathBuf {
    output.with_extension("webcam.mkv")
}

/// Cameras on this system; empty when there are none or they cannot be listed.
pub fn cameras() -> Vec<CameraDevice> {
    #[cfg(windows)]
    {
        crate::mf::devices().unwrap_or_else(|err| {
            log::warn!("cannot list cameras: {err}");
            Vec::new()
        })
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(width: u32, height: u32, fps: u32, format: CameraFormat) -> CameraMode {
        CameraMode {
            width,
            height,
            rate: FrameRate::new(fps, 1),
            format,
        }
    }

    #[test]
    fn an_end_that_comes_first_still_tells_why_the_camera_stopped() {
        // The recording ends before the encoder thread has looked at the pictures: a
        // camera that could not be opened has already let them go and says why; one
        // that is still opening delivered no picture.
        for failed in [true, false] {
            let shared = Shared {
                state: Mutex::new(if failed {
                    CameraState::Failed(WebcamError::Device("in use".into()))
                } else {
                    CameraState::Opening
                }),
                latest: Mutex::new(None),
                subscriber: Mutex::new(None),
                stop: AtomicBool::new(false),
            };
            let (pictures, frames) = bounded::<CameraFrame>(QUEUE);
            let (end_tx, end) = bounded(1);
            end_tx.send(Time::from_millis(500)).unwrap();
            let pictures = (!failed).then_some(pictures);
            let (ready, _ready) = bounded(0);
            let error = Mutex::new(None);
            let output = std::env::temp_dir().join(format!(
                "ct-webcam-end-first-{}-{failed}.mkv",
                std::process::id()
            ));
            let target = Target {
                output: &output,
                hardware: false,
                camera: &shared,
                error: &error,
            };
            let recording = record(frames, end, &RecordingClock::start(), &target, ready);
            let expected = if failed {
                WebcamError::Device("in use".into())
            } else {
                WebcamError::NoPicture
            };
            assert_eq!(
                recording,
                WebcamRecording {
                    path: None,
                    frames: 0,
                    error: Some(expected),
                }
            );
            assert!(!output.exists());
            drop(pictures);
        }
    }

    #[test]
    fn modes_are_ranked_by_size_then_rate_then_format() {
        use CameraFormat::{Mjpeg, Nv12, Yuy2};
        let modes = [
            mode(640, 480, 30, Yuy2),
            mode(1920, 1080, 5, Yuy2),
            mode(1920, 1080, 30, Mjpeg),
            mode(1280, 720, 10, Yuy2),
            mode(1280, 720, 30, Mjpeg),
            mode(1280, 720, 30, Nv12),
            mode(1280, 960, 30, Mjpeg),
        ];
        let hd = CameraResolution::Size {
            width: 1280,
            height: 720,
        };
        // Exact size first, then the faster rate, then the cheaper format.
        assert_eq!(rank_modes(&modes, Some(0), hd)[..3], [5, 4, 3]);
        let full_hd = CameraResolution::Size {
            width: 1920,
            height: 1080,
        };
        assert_eq!(rank_modes(&modes, None, full_hd)[..2], [2, 1]);
        // No 800×600: the nearest size wins.
        let svga = CameraResolution::Size {
            width: 800,
            height: 600,
        };
        assert_eq!(rank_modes(&modes, None, svga)[0], 0);
        let xga = CameraResolution::Size {
            width: 1024,
            height: 768,
        };
        assert_eq!(rank_modes(&modes, None, xga)[0], 5);
        // The device default is the current mode, then modes of its size.
        assert_eq!(rank_modes(&modes, Some(0), CameraResolution::Default)[0], 0);
        assert_eq!(
            rank_modes(&modes, Some(3), CameraResolution::Default)[..3],
            [3, 5, 4]
        );
        // Without a current mode, 720p is aimed for.
        assert_eq!(rank_modes(&modes, None, CameraResolution::Default)[0], 5);
        assert!(rank_modes(&[], None, hd).is_empty());
    }

    #[test]
    fn automatic_takes_full_hd_at_thirty_then_hd_then_the_camera_setting() {
        use CameraFormat::{Mjpeg, Nv12, Yuy2};
        let auto = CameraResolution::Automatic;
        assert_eq!(CameraResolution::default(), auto);
        // A 4K camera set to 640×480, as delivered.
        let modes = [
            mode(640, 480, 30, Yuy2),
            mode(3840, 2160, 30, Nv12),
            mode(1920, 1080, 60, Nv12),
            mode(1920, 1080, 30, Mjpeg),
            mode(1920, 1080, 5, Yuy2),
            mode(1280, 720, 30, Nv12),
        ];
        // Full HD; 30 fps is enough for a face and half the work of 60, then 60, and
        // jerky rates last.
        assert_eq!(rank_modes(&modes, Some(0), auto)[..3], [3, 2, 4]);
        // Without Full HD: HD.
        let no_full_hd = [modes[0], modes[1], modes[5]];
        assert_eq!(rank_modes(&no_full_hd, Some(0), auto)[0], 2);
        let hd_only = [mode(1280, 720, 60, Nv12), mode(1280, 720, 25, Yuy2)];
        assert_eq!(rank_modes(&hd_only, None, auto), [1, 0]);
        // Neither: what the camera is set to.
        let small = [mode(320, 240, 30, Yuy2), mode(640, 480, 30, Yuy2)];
        assert_eq!(rank_modes(&small, Some(1), auto)[0], 1);
        // The camera's own setting is still there to choose.
        assert_eq!(rank_modes(&modes, Some(0), CameraResolution::Default)[0], 0);
    }

    #[test]
    fn rates_above_sixty_do_not_beat_cheaper_formats() {
        let modes = [
            mode(1280, 720, 120, CameraFormat::Mjpeg),
            mode(1280, 720, 60, CameraFormat::Nv12),
        ];
        let hd = CameraResolution::Size {
            width: 1280,
            height: 720,
        };
        assert_eq!(rank_modes(&modes, None, hd), [1, 0]);
    }

    #[test]
    fn resolutions_are_listed_once_with_their_best_rate() {
        let modes = [
            mode(640, 480, 30, CameraFormat::Yuy2),
            mode(1920, 1080, 5, CameraFormat::Yuy2),
            mode(1920, 1080, 30, CameraFormat::Mjpeg),
            mode(1280, 720, 30, CameraFormat::Nv12),
        ];
        let sizes: Vec<(u32, u32, u32)> = resolutions(&modes)
            .iter()
            .map(|m| (m.width, m.height, m.rate.nominal_fps()))
            .collect();
        assert_eq!(sizes, [(1920, 1080, 30), (1280, 720, 30), (640, 480, 30)]);
    }

    #[test]
    fn camera_rates_become_common_rates() {
        let rate = |num, den| standard_rate(FrameRate::new(num, den));
        assert_eq!(rate(10_000_000, 333_333), FrameRate::FPS_30);
        assert_eq!(rate(10_000_000, 333_667), FrameRate::FPS_29_97);
        assert_eq!(rate(15, 1), FrameRate::new(15, 1));
        assert_eq!(rate(15, 2), FrameRate::new(15, 2));
        assert_eq!(rate(10_000_000, 166_667), FrameRate::FPS_60);
        // Uncommon rates are kept, rounded to whole frames.
        assert_eq!(rate(90, 1), FrameRate::new(90, 1));
        assert_eq!(rate(1, 1), FrameRate::new(1, 1));
    }

    #[test]
    fn thumbnails_take_every_nth_pixel_as_rgba() {
        // 4×2 pixels: blue, green, red, white / black ...
        let mut bgra = vec![0u8; 4 * 2 * 4];
        bgra[..16].copy_from_slice(&[
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
        ]);
        let frame = CameraFrame {
            bgra: Arc::new(bgra),
            width: 4,
            height: 2,
            captured: Instant::now(),
            sequence: 1,
        };
        let (size, rgba) = frame.thumbnail_rgba(2);
        assert_eq!(size, [2, 1]);
        assert_eq!(rgba, [0, 0, 255, 255, 255, 0, 0, 255]);
        let (size, rgba) = frame.thumbnail_rgba(100);
        assert_eq!(size, [4, 2]);
        assert_eq!(&rgba[4..8], &[0, 255, 0, 255]);
    }

    /// A camera whose thread has ended its session with `failure`.
    fn failed_camera(failure: WebcamError) -> Shared {
        Shared {
            state: Mutex::new(CameraState::Failed(failure)),
            latest: Mutex::new(None),
            subscriber: Mutex::new(None),
            stop: AtomicBool::new(false),
        }
    }

    /// Runs the encoder thread's work on this thread: the camera has queued `pictures`
    /// (taken at these instants) and failed, and the recording has ended at `end`, all
    /// before the encoder looked (on a busy machine its thread can start that late).
    fn record_late(output: &Path, pictures: &[Instant], end: Time) -> WebcamRecording {
        let failure = WebcamError::Device("unplugged".into());
        let camera = failed_camera(failure.clone());
        let (frames_tx, frames) = bounded(QUEUE);
        for &captured in pictures {
            frames_tx
                .send(CameraFrame {
                    bgra: Arc::new([90, 90, 90, 255].repeat(64 * 48)),
                    width: 64,
                    height: 48,
                    captured,
                    sequence: 0,
                })
                .unwrap();
        }
        drop(frames_tx);
        let (end_tx, end_rx) = bounded(1);
        end_tx.send(end).unwrap();
        let error = Mutex::new(None);
        let target = Target {
            output,
            hardware: false,
            camera: &camera,
            error: &error,
        };
        let (ready, _) = bounded(0);
        record(frames, end_rx, &RecordingClock::start(), &target, ready)
    }

    #[test]
    fn a_camera_failure_counts_however_late_the_encoder_looks() {
        let dir = std::env::temp_dir().join(format!("ct-webcam-late-{}", std::process::id()));
        let failure = Some(WebcamError::Device("unplugged".into()));
        // The camera failed before its first picture: that is the reason, not the
        // missing picture.
        let none = record_late(&dir.join("none.mkv"), &[], Time::from_millis(500));
        assert_eq!(none.error, failure);
        assert_eq!((none.path, none.frames), (None, 0));
        // It failed after three pictures: they are kept, but the last one is not held
        // over the time after the failure.
        let start = Instant::now();
        let pictures = [0, 33, 67].map(|ms| start + Duration::from_millis(ms));
        let output = dir.join("three.mkv");
        let three = record_late(&output, &pictures, Time::from_seconds(1.0));
        assert_eq!(three.error, failure);
        assert_eq!(
            (three.path.as_deref(), three.frames),
            (Some(output.as_path()), 3)
        );
        let duration = ct_media::probe(&output).unwrap().duration;
        assert!(duration < Time::from_millis(200), "{duration:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_webcam_file_sits_next_to_the_recording() {
        assert_eq!(
            webcam_path(Path::new("Videos/Recording 1.mkv")),
            Path::new("Videos/Recording 1.webcam.mkv")
        );
    }
}

#[cfg(test)]
mod detach_tests;

#[cfg(test)]
mod device_gate_tests;
