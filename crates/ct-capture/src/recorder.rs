//! Recording session: screen frames at a constant rate, audio tracks and the cursor log
//! into one Matroska file plus a cursor sidecar, all on one pause-aware clock.

mod cursor_samples;
mod drawing;
mod first_frame;
pub use drawing::DrawingFrame;
use drawing::DrawingGeometry;
mod startup;
mod worker;

use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, unbounded};
use ct_media::{
    AudioSettings, AudioStream, InputFormat, MediaError, RateControl, VideoSettings, VideoStream,
};
use ct_model::cursor::{CursorRecord, CursorWriter, MouseButton};
use ct_model::{FrameRate, Time};

use crate::audio::{
    AudioCapture, AudioCaptureError, AudioHealth, open_microphone, open_requested_system_audio,
    open_system_audio,
};
use crate::clock::RecordingClock;
use crate::encoders::{self, Quality};
use crate::finish_trace::audio_summary::{Source as AudioSource, Summary as AudioSummary};
use crate::finish_trace::{Event, Identity, Kind, Stage, Trace};
use crate::markers::{RecordingMarkers, SharedCursorWriter};
use crate::webcam::{CameraResolution, CameraState, Webcam, WebcamError};
use crate::win::{self, InputEvent, InputHooks, ScreenGrabber, Target};
use ct_model::media::stream_title;

#[derive(Debug, Clone, PartialEq)]
pub enum CaptureSource {
    /// Whole monitor by its display number ([`win::MonitorInfo::index`]).
    Monitor(usize),
    /// A window by raw handle.
    Window(usize),
    /// A rectangle `[x, y, width, height]` in pixels of a monitor (display number).
    Region { monitor: usize, rect: [u32; 4] },
    /// A region selected on a physical display snapshot, revalidated after countdown.
    SelectedRegion(crate::region::Selection),
}

#[derive(Debug, Clone, PartialEq)]
pub struct RecordingSettings {
    pub source: CaptureSource,
    /// Nominal output frames per second. Distinct screen updates may be less frequent.
    pub fps: u32,
    /// `None`: no microphone; `Some(None)`: default microphone; `Some(Some(name))`.
    pub microphone: Option<Option<String>>,
    pub system_audio: bool,
    /// Log key presses (for keystroke callouts). Off by default for privacy.
    pub keystrokes: bool,
    pub hardware_encoding: bool,
    /// Record a camera as a separate video stream of the common container.
    pub webcam: Option<WebcamSettings>,
    /// Output `.mkv` path; the cursor log is written next to it. Existing files are
    /// refused. Managed sessions use the recovery registry's private working paths.
    pub output: PathBuf,
}

/// Which camera to record, and at what resolution.
#[derive(Debug, Clone, PartialEq)]
pub struct WebcamSettings {
    /// The camera's [`crate::webcam::CameraDevice::id`].
    pub device: String,
    pub resolution: CameraResolution,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    pub path: PathBuf,
    pub cursor_path: PathBuf,
    pub duration: Time,
    pub frames: u64,
    /// The webcam file, when a camera was recorded and delivered pictures.
    pub webcam: Option<PathBuf>,
    /// Why the webcam recorded nothing or stopped early. The screen recording is
    /// complete regardless.
    pub webcam_error: Option<WebcamError>,
    /// Successful managed publication remains recoverable through editor adoption.
    pub session: Option<crate::recovery::PublishedRecording>,
    /// Overloaded audio callbacks drop instead of blocking; their gaps are silence.
    pub dropped_audio_frames: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum RecorderError {
    #[error("screen capture: {0}")]
    Capture(String),
    #[error(transparent)]
    WindowTarget(#[from] crate::win::window_target::WindowTargetError),
    #[error(transparent)]
    InputHook(#[from] crate::win::InputHookError),
    #[error(transparent)]
    Audio(#[from] AudioCaptureError),
    #[error(transparent)]
    Media(#[from] MediaError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("no picture was captured")]
    NoFrames,
    /// The recording ended early because of `error`. `frames` pictures were encoded
    /// until then; the file holds them as far as it could be finished.
    #[error("{error}")]
    Interrupted {
        frames: u64,
        error: Box<RecorderError>,
    },
}

pub struct Recorder {
    drawing_geometry: DrawingGeometry,
    clock: RecordingClock,
    finish_context: Option<Identity>,
    grabber: ScreenGrabber,
    screen_cadence: crate::ScreenCadence,
    mic: Option<AudioCapture>,
    system: Option<AudioCapture>,
    audio_health: [Option<AudioHealth>; 2],
    hooks: Option<InputHooks>,
    stop: Arc<AtomicBool>,
    encoder: Option<JoinHandle<Result<u64, RecorderError>>>,
    cursor: Option<JoinHandle<std::io::Result<()>>>,
    markers: Option<RecordingMarkers<BufWriter<File>>>,
    webcam: Option<Webcam>,
    webcam_error: Option<WebcamError>,
    session: Option<crate::recovery::Session>,
    output: PathBuf,
    cursor_path: PathBuf,
}

/// Quality of the screen video on each encoder's scale. Hardware encoding is preferred
/// when allowed: it is cheap at high resolutions.
const SCREEN_QUALITY: Quality = Quality {
    hardware: 19,
    software: 18,
};

/// Bound camera readiness before declaring container streams. An unavailable camera
/// is omitted with a warning, so it cannot keep the screen from starting indefinitely.
const WEBCAM_READY_WAIT: Duration = Duration::from_secs(3);

impl Recorder {
    /// Creates a real Recorder around a caller-supplied stand-in encoder thread.
    /// No capture, audio, camera or input-hook device is opened. The caller owns
    /// generated media/cursor bytes and must supply managed working paths when a
    /// recovery session is present. Ordinary pause, Stop, Drop and publication
    /// behavior is retained; the closure must cooperate with the stop flag.
    #[cfg(any(test, feature = "test-support"))]
    #[doc(hidden)]
    pub fn device_free_fixture(
        session: Option<crate::recovery::Session>,
        output: PathBuf,
        cursor_path: PathBuf,
        encoder: impl FnOnce(Arc<AtomicBool>) -> Result<u64, RecorderError> + Send + 'static,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let encoder = {
            let stop = stop.clone();
            std::thread::spawn(move || encoder(stop))
        };
        Self {
            drawing_geometry: DrawingGeometry::default(),
            clock: RecordingClock::start(),
            finish_context: None,
            grabber: ScreenGrabber::idle(),
            screen_cadence: crate::ScreenCadence::Default,
            mic: None,
            system: None,
            audio_health: [None, None],
            hooks: None,
            stop,
            encoder: Some(encoder),
            cursor: None,
            markers: None,
            webcam: None,
            webcam_error: None,
            session,
            output,
            cursor_path,
        }
    }

    pub fn start(settings: RecordingSettings) -> Result<Self, RecorderError> {
        Self::start_with_camera(settings, None)
    }

    /// Like [`Recorder::start`], recording `camera` (a camera that is already running,
    /// e.g. for a preview) when the settings ask for a webcam. Without such a camera
    /// the one in the settings is opened. The webcam never keeps the screen recording
    /// from starting: its problems are reported by [`Recorder::webcam_error`].
    pub fn start_with_camera(
        settings: RecordingSettings,
        camera: Option<Webcam>,
    ) -> Result<Self, RecorderError> {
        Self::start_inner(settings, camera, None)
    }

    pub fn start_managed(
        mut settings: RecordingSettings,
        camera: Option<Webcam>,
        session: crate::recovery::Session,
    ) -> Result<Self, RecorderError> {
        settings.output = session.paths().media.clone();
        let started = Self::start_inner(settings, camera, Some(session.clone()));
        startup::complete(&session, started)
    }

    fn start_inner(
        settings: RecordingSettings,
        camera: Option<Webcam>,
        session: Option<crate::recovery::Session>,
    ) -> Result<Self, RecorderError> {
        let source = settings.source.clone();
        startup::with_window_check(&source, win::window_target::check, || {
            Self::start_ready(settings, camera, session)
        })
    }

    fn start_ready(
        settings: RecordingSettings,
        camera: Option<Webcam>,
        session: Option<crate::recovery::Session>,
    ) -> Result<Self, RecorderError> {
        let monitors = win::monitors();
        let monitor = |index: usize| monitors.iter().find(|m| m.index == index).cloned();
        let (target, crop, origin) = match &settings.source {
            CaptureSource::Monitor(i) => {
                let m = monitor(*i)
                    .ok_or_else(|| RecorderError::Capture(format!("display {i} not found")))?;
                (Target::Monitor(*i), None, m.origin)
            }
            CaptureSource::Region { monitor: i, rect } => {
                let m = monitor(*i)
                    .ok_or_else(|| RecorderError::Capture(format!("display {i} not found")))?;
                let selection = crate::region::Selection::new(m.geometry(), *rect)
                    .map_err(|error| RecorderError::Capture(error.to_string()))?;
                (
                    Target::SelectedMonitor(selection.monitor().clone()),
                    Some(selection.rect()),
                    selection.desktop_origin(),
                )
            }
            CaptureSource::SelectedRegion(selection) => {
                let current: Vec<_> = monitors.iter().map(win::MonitorInfo::geometry).collect();
                selection
                    .revalidate(&current)
                    .map_err(|error| RecorderError::Capture(error.to_string()))?;
                (
                    Target::SelectedMonitor(selection.monitor().clone()),
                    Some(selection.rect()),
                    selection.desktop_origin(),
                )
            }
            CaptureSource::Window(handle) => {
                let (origin, _) = win::window_rect(*handle)
                    .ok_or_else(|| RecorderError::Capture("window not found".into()))?;
                (Target::Window(*handle), None, origin)
            }
        };
        let frame_rate = FrameRate::new(settings.fps.clamp(1, 240), 1);
        let (mut grabber, screen_cadence) =
            ScreenGrabber::start_with_output_rate(&target, crop, Some(frame_rate.nominal_fps()))
                .map_err(RecorderError::Capture)?;
        let first = first_frame::wait(&mut grabber, Duration::from_secs(2))?;
        let size = [first.width & !1, first.height & !1];

        // Recording time stands still until every file can be written: opening the
        // encoders takes a moment, and sound, pointer and webcam must not run ahead of
        // the first screen picture. The audio devices send nothing while it stands.
        let clock = RecordingClock::start();
        clock.pause();
        let mic = match &settings.microphone {
            Some(name) => Some(open_microphone(name.as_deref(), clock.clone())?),
            None => None,
        };
        let system = open_requested_system_audio(settings.system_audio, || {
            open_system_audio(clock.clone())
        })?;

        let video = VideoStream {
            settings: VideoSettings {
                // Chosen when the file is created.
                encoder: String::new(),
                width: size[0],
                height: size[1],
                frame_rate,
                rate: RateControl::Quality(SCREEN_QUALITY.software),
                keyframe_interval: Some(frame_rate.nominal_fps() * 2),
                preset: None,
            },
            title: Some(stream_title::SCREEN.into()),
            input: InputFormat::Bgra,
        };
        let hardware = settings.hardware_encoding;
        let audio_stream = |capture: &AudioCapture, title: &str| AudioStream {
            settings: AudioSettings {
                encoder: "aac".into(),
                sample_rate: capture.sample_rate,
                channels: 2,
                bitrate: Some(192_000),
            },
            title: Some(title.into()),
        };
        let mut audio_streams = Vec::new();
        let mut audio_inputs = Vec::new();
        if let Some(m) = &mic {
            audio_streams.push(audio_stream(m, stream_title::MICROPHONE));
            audio_inputs.push((m.blocks.clone(), m.sample_rate));
        }
        if let Some(s) = &system {
            audio_streams.push(audio_stream(s, stream_title::SYSTEM_AUDIO));
            audio_inputs.push((s.blocks.clone(), s.sample_rate));
        }
        if let Some(dir) = settings.output.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Opened before the encoder thread starts: an error after that point would have
        // to stop the thread again, or it would keep encoding until the process exits.
        let cursor_path = session.as_ref().map_or_else(
            || settings.output.with_extension(ct_brand_cursor_ext()),
            |session| session.paths().cursor.clone(),
        );
        if session.is_none() {
            let reserved = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&settings.output)?;
            drop(reserved);
        }
        let cursor_file = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&cursor_path)
        {
            Ok(file) => file,
            Err(error) => {
                if session.is_none() {
                    let _ = std::fs::remove_file(&settings.output);
                }
                return Err(error.into());
            }
        };
        let cursor_log = Arc::new(Mutex::new(CursorWriter::new(
            BufWriter::new(cursor_file),
            size[0],
            size[1],
        )?));
        let stop = Arc::new(AtomicBool::new(false));
        let mut webcam = settings.webcam.as_ref().map(|choice| {
            camera.unwrap_or_else(|| Webcam::open(&choice.device, choice.resolution))
        });
        let (camera_input, mut webcam_error) = match webcam
            .as_ref()
            .map(|camera| worker::camera_input(camera, WEBCAM_READY_WAIT))
        {
            Some(Ok(input)) => (Some(input), None),
            Some(Err(error)) => {
                webcam = None;
                (None, Some(error))
            }
            None => (None, None),
        };
        let mut videos = vec![(video, SCREEN_QUALITY)];
        if let Some(input) = &camera_input {
            let size = input.size();
            videos.push((
                VideoStream {
                    settings: VideoSettings {
                        encoder: String::new(),
                        width: size[0],
                        height: size[1],
                        frame_rate: input.rate,
                        rate: RateControl::Quality(20),
                        keyframe_interval: Some(input.rate.nominal_fps() * 2),
                        preset: None,
                    },
                    title: Some(stream_title::WEBCAM.into()),
                    input: InputFormat::Bgra,
                },
                Quality {
                    hardware: 21,
                    software: 20,
                },
            ));
        }
        // FFmpeg contexts stay on the encoder thread; it reports whether it could start.
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let encoder = {
            let (latest, clock, stop) = (grabber.latest.clone(), clock.clone(), stop.clone());
            let output = settings.output.clone();
            let mut inputs = worker::Inputs {
                latest,
                rate: frame_rate,
                audio: audio_inputs,
                camera: camera_input,
                clock,
                stop,
                cursor: cursor_log.clone(),
                cursor_path: cursor_path.clone(),
                session: session.clone(),
            };
            std::thread::Builder::new()
                .name("recording-encoder".into())
                .spawn(move || {
                    let created = encoders::create_recording_writer(
                        &output,
                        &videos,
                        &audio_streams,
                        hardware,
                    );
                    let writer = match created {
                        Ok((w, camera_error)) => {
                            if camera_error.is_some() {
                                inputs.camera = None;
                            }
                            let _ = ready_tx.send(Ok(camera_error));
                            w
                        }
                        Err(err) => {
                            let _ = ready_tx.send(Err(err.to_string()));
                            return Err(RecorderError::Media(err));
                        }
                    };
                    worker::run(writer, inputs)
                })
                .expect("spawning the recording encoder")
        };
        startup::assemble(clock.clone(), stop.clone(), encoder, |encoder| {
            let started = ready_rx
                .recv()
                .unwrap_or_else(|_| Err("the encoder thread stopped".into()));
            if let Err(err) = started {
                // Nothing was recorded: remove the empty cursor log again, the webcam file,
                // and the video file when opening it got as far as creating it (an encoder
                // that cannot be opened fails after that).
                let _ = encoder
                    .take()
                    .expect("startup still owns the encoder")
                    .join();
                drop(cursor_log);
                if session.is_none() {
                    let _ = std::fs::remove_file(&cursor_path);
                    let _ = std::fs::remove_file(&settings.output);
                }
                return Err(RecorderError::Capture(err));
            }
            if let Ok(Some(error)) = started {
                webcam_error = Some(WebcamError::Encoder(error));
                webcam = None;
            }

            let (input_tx, input_rx) = unbounded();
            let hooks = InputHooks::start(input_tx, settings.keystrokes)?;
            let markers = RecordingMarkers::new(clock.clone(), cursor_log.clone());
            let cursor = {
                let (clock, stop) = (clock.clone(), stop.clone());
                let window = match settings.source {
                    CaptureSource::Window(h) => Some(h),
                    _ => None,
                };
                std::thread::Builder::new()
                    .name("cursor-log".into())
                    .spawn(move || cursor_loop(cursor_log, origin, window, clock, stop, input_rx))
                    .expect("spawning the cursor logger")
            };
            // Everything is ready: time 0 of the recording is now.
            clock.resume();

            Ok(Self {
                drawing_geometry: DrawingGeometry {
                    origin,
                    size,
                    window: match settings.source {
                        CaptureSource::Window(h) => Some(h),
                        _ => None,
                    },
                },
                clock,
                finish_context: None,
                grabber,
                screen_cadence,
                audio_health: [
                    mic.as_ref().map(AudioCapture::health),
                    system.as_ref().map(AudioCapture::health),
                ],
                mic,
                system,
                hooks: Some(hooks),
                stop,
                encoder: encoder.take(),
                cursor: Some(cursor),
                markers: Some(markers),
                webcam,
                webcam_error,
                session,
                output: settings.output,
                cursor_path,
            })
        })
    }

    /// Freezes the shared boundary on the command thread before asynchronous teardown.
    /// This requests no native teardown and does not stop the queue consumer early.
    pub fn freeze_stop_boundary(&self) -> Time {
        self.clock.stop()
    }

    /// Keeps managed working files leased while finalization awaits UI adoption.
    pub fn recovery_lease(&self) -> Option<crate::recovery::Session> {
        self.session.clone()
    }

    pub fn pause(&self) {
        self.clock.pause();
    }

    pub fn resume(&self) {
        self.clock.resume();
    }

    /// Screen update policy applied at start. This is not a measured rate.
    pub fn screen_cadence(&self) -> crate::ScreenCadence {
        self.screen_cadence
    }

    pub fn is_paused(&self) -> bool {
        self.clock.is_paused()
    }

    pub fn elapsed(&self) -> Time {
        self.clock.now()
    }

    /// Writes an explicit chapter point to the incremental input log. Paused
    /// commands are ignored. Errors are returned before the UI confirms the mark.
    pub fn add_marker(&self, label: impl Into<String>) -> std::io::Result<Option<Time>> {
        if self.stop.load(Ordering::Relaxed) || self.has_failed() {
            return Err(std::io::Error::other("the recording has stopped"));
        }
        self.markers
            .as_ref()
            .ok_or_else(|| std::io::Error::other("the recording log is unavailable"))?
            .add(label)
    }

    /// Whether the recording ended by itself because of an error (a full disk, a
    /// failing encoder). [`Recorder::stop`] then returns the error
    /// ([`RecorderError::Interrupted`]); what was recorded until then stays in
    /// [`Recorder::output`].
    pub fn has_failed(&self) -> bool {
        self.encoder.as_ref().is_some_and(JoinHandle::is_finished)
            || self.cursor.as_ref().is_some_and(JoinHandle::is_finished)
            || self.grabber.has_ended()
            || self
                .audio_health
                .iter()
                .flatten()
                .any(|health| health.failure().is_some())
    }

    /// The video file being written.
    pub fn output(&self) -> &Path {
        &self.output
    }

    pub fn is_managed(&self) -> bool {
        self.session.is_some()
    }

    /// The cursor log written next to the video.
    pub fn cursor_path(&self) -> &Path {
        &self.cursor_path
    }

    /// Whether a camera is being recorded.
    pub fn has_webcam(&self) -> bool {
        self.webcam.is_some()
    }

    /// Why the webcam is not recording (it failed to open, was disconnected, or its
    /// encoder failed). The screen recording goes on regardless.
    pub fn webcam_error(&self) -> Option<WebcamError> {
        self.webcam_error.clone().or_else(|| {
            self.webcam
                .as_ref()
                .and_then(|camera| match camera.state() {
                    CameraState::Failed(error) => Some(error),
                    CameraState::Stopped => Some(WebcamError::Stopped),
                    _ => None,
                })
        })
    }

    /// The webcam file being written (it exists once the camera delivered a picture).
    pub fn webcam_output(&self) -> Option<&Path> {
        // The separate-file API remains for old interrupted-import callers. A
        // common recording's camera is discovered from its video stream title.
        None
    }

    /// Peak levels since the last call (microphone, system audio).
    pub fn levels(&self) -> (Option<f32>, Option<f32>) {
        (
            self.mic.as_ref().map(AudioCapture::take_peak),
            self.system.as_ref().map(AudioCapture::take_peak),
        )
    }

    fn finish_trace(&mut self, kind: Kind) -> Trace {
        let identity = *self
            .finish_context
            .get_or_insert_with(|| Identity::new(kind));
        Trace::logging(identity)
    }

    fn shutdown(&mut self, trace: &Trace<impl Fn(Event)>) -> Result<u64, RecorderError> {
        self.clock.stop();
        trace.step(Stage::Shutdown, || {
            self.markers = None;
            // Producers close before the worker drains its bounded queues. The clock
            // already rejects post-stop data, including a callback that was in flight.
            trace.step(Stage::Hooks, || self.hooks = None);
            trace.step(Stage::AudioHealth, || {
                for health in self.audio_health.iter().flatten() {
                    health.begin_closing();
                }
            });
            trace.close_audio(
                &mut self.mic,
                AudioSource::Microphone,
                AudioCapture::diagnostics,
                AudioSummary::log,
            );
            trace.close_audio(
                &mut self.system,
                AudioSource::SystemAudio,
                AudioCapture::diagnostics,
                AudioSummary::log,
            );
            let capture_ended = self.grabber.has_ended();
            let capture = trace.step(Stage::ScreenCapture, || self.grabber.finish());
            self.stop.store(true, Ordering::Release);
            let frames = trace.step(Stage::EncoderJoin, || match self.encoder.take() {
                Some(t) => t.join().unwrap_or(Err(RecorderError::NoFrames)),
                None => Ok(0),
            });
            let cursor = trace.step(Stage::CursorJoin, || {
                self.cursor.take().map_or(Ok(()), |thread| {
                    thread
                        .join()
                        .unwrap_or_else(|_| Err(std::io::Error::other("the cursor logger stopped")))
                })
            });
            trace.step(Stage::Webcam, || self.webcam = None);
            let frames = frames?;
            cursor.map_err(|error| RecorderError::Interrupted {
                frames,
                error: Box::new(error.into()),
            })?;
            // Capture loss still finishes queued audio/video and closes the sidecar
            // above. The caller keeps the resulting common file available for recovery.
            if capture_ended || capture.is_err() {
                return Err(RecorderError::Interrupted {
                    frames,
                    error: Box::new(RecorderError::Capture(
                        capture
                            .err()
                            .unwrap_or_else(|| "the screen capture source ended".into()),
                    )),
                });
            }
            if let Some(error) = self
                .audio_health
                .iter()
                .flatten()
                .find_map(AudioHealth::failure)
            {
                return Err(RecorderError::Interrupted {
                    frames,
                    error: Box::new(RecorderError::Audio(error)),
                });
            }
            Ok(frames)
        })
    }

    /// Finishes every stream at one frozen stop boundary, then publishes a managed
    /// recording. Camera failures remain warnings on a usable common recording.
    pub fn stop(mut self) -> Result<Recording, RecorderError> {
        let duration = self.clock.stop();
        let trace = self.finish_trace(Kind::Stop);
        trace.step(Stage::Operation, || {
            let webcam_error = self.webcam_error();
            let dropped_audio_frames = self.mic.as_ref().map_or(0, AudioCapture::dropped_frames)
                + self.system.as_ref().map_or(0, AudioCapture::dropped_frames);
            let frames = self.shutdown(&trace)?;
            let session = self
                .session
                .as_ref()
                .map(|session| trace.step(Stage::Publication, || session.finish_unique()))
                .transpose()?;
            let path = session
                .as_ref()
                .map_or_else(|| self.output.clone(), |session| session.path.clone());
            let cursor_path = session
                .as_ref()
                .and_then(|session| session.cursor_path.clone())
                .unwrap_or_else(|| self.cursor_path.clone());
            Ok(Recording {
                path,
                cursor_path,
                duration,
                frames,
                webcam: None,
                webcam_error,
                session,
                dropped_audio_frames,
            })
        })
    }

    /// Stops and removes everything that was recorded. The files go to the recycle bin
    /// where there is one, so a recording discarded by mistake can be restored.
    pub fn discard(mut self) -> std::io::Result<()> {
        self.clock.stop();
        let trace = self.finish_trace(Kind::Discard);
        trace.step(Stage::Operation, || {
            let _ = self.shutdown(&trace);
            let files: Vec<&Path> = [Some(&self.output), Some(&self.cursor_path)]
                .into_iter()
                .flatten()
                .map(PathBuf::as_path)
                .filter(|path| path.exists())
                .collect();
            if !trace.step(Stage::Recycle, || win::move_to_recycle_bin(&files)) {
                for file in files {
                    trace.step(Stage::Remove, || std::fs::remove_file(file))?;
                }
            }
            if let Some(session) = &self.session {
                trace.step(Stage::RegistryDiscard, || session.discard())?;
            }
            Ok(())
        })
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        if self.encoder.is_some() {
            self.clock.stop();
            let trace = self.finish_trace(Kind::Drop);
            trace.step(Stage::DropShutdown, || {
                let _ = self.shutdown(&trace);
            });
        }
    }
}

fn ct_brand_cursor_ext() -> &'static str {
    "ctcursor"
}

/// The encoder thread's result: the number of pictures written, or the first error
/// together with the number of pictures written before it.
fn encoding_result(
    written: u64,
    encoded: Result<(), RecorderError>,
    finished: Result<(), RecorderError>,
) -> Result<u64, RecorderError> {
    let error = match (encoded, finished) {
        (Ok(()), Ok(())) => return Ok(written),
        (Ok(()), Err(err)) => err,
        (Err(err), finished) => {
            if let Err(finish) = finished {
                log::warn!("finishing the recording after an error: {finish}");
            }
            err
        }
    };
    Err(RecorderError::Interrupted {
        frames: written,
        error: Box::new(error),
    })
}

/// Leaves presses on windows that the recording does not show (the recording bar) out
/// of the cursor log, together with the releases that belong to them.
#[derive(Debug, Default)]
struct HiddenPresses(Vec<MouseButton>);

impl HiddenPresses {
    /// Whether a button event belongs in the cursor log.
    fn keep(&mut self, button: MouseButton, down: bool, hidden: bool) -> bool {
        let pressed_hidden = self.0.contains(&button);
        self.0.retain(|b| *b != button);
        if !down {
            // A release goes with its press, wherever the pointer is now.
            return !pressed_hidden;
        }
        if hidden {
            self.0.push(button);
        }
        !hidden
    }
}

fn cursor_loop(
    writer: SharedCursorWriter<BufWriter<File>>,
    origin: [i32; 2],
    window: Option<usize>,
    clock: RecordingClock,
    stop: Arc<AtomicBool>,
    input: Receiver<InputEvent>,
) -> std::io::Result<()> {
    let mut samples = cursor_samples::CursorSamples::default();
    let mut hidden_presses = HiddenPresses::default();
    let mut last_flush = Instant::now();
    loop {
        let stopping = stop.load(Ordering::Acquire);
        // Windows can move during the recording.
        let origin = window
            .and_then(|h| win::window_rect(h).map(|r| r.0))
            .unwrap_or(origin);
        let mut writer = writer
            .lock()
            .map_err(|_| std::io::Error::other("the cursor logger stopped"))?;
        if !clock.is_paused()
            && let Some((pos, handle, visible)) = win::cursor_state()
        {
            let local = [pos[0] - origin[0], pos[1] - origin[1]];
            samples.record(
                &mut *writer,
                (local, handle, visible),
                Instant::now(),
                || clock.now(),
                win::cursor_image,
            )?;
        }
        for event in input.try_iter() {
            match event {
                InputEvent::Button {
                    at,
                    pos,
                    button,
                    down,
                    hidden,
                } => {
                    if hidden_presses.keep(button, down, hidden)
                        && let Some(t) = clock.at(at)
                    {
                        writer.write(&CursorRecord::Click {
                            t,
                            x: (pos[0] - origin[0]) as f32,
                            y: (pos[1] - origin[1]) as f32,
                            button,
                            down,
                        })?;
                    }
                }
                InputEvent::Key { at, keys } => {
                    if let Some(t) = clock.at(at) {
                        writer.write(&CursorRecord::Key { t, keys })?;
                    }
                }
            }
        }
        if last_flush.elapsed() > Duration::from_millis(500) {
            writer.flush()?;
            last_flush = Instant::now();
        }
        drop(writer);
        if stopping {
            break;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    if let Ok(mut writer) = writer.lock() {
        writer.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[path = "audio_health_tests.rs"]
    mod audio_health_tests;
    #[path = "finish_trace_tests.rs"]
    mod finish_trace_tests;
    #[path = "freeze_stop_tests.rs"]
    mod freeze_stop_tests;

    /// A session around a stand-in encoder thread, without capture devices.
    fn session(
        encoder: impl FnOnce(Arc<AtomicBool>) -> Result<u64, RecorderError> + Send + 'static,
    ) -> Recorder {
        Recorder::device_free_fixture(
            None,
            PathBuf::from("Recording.mkv"),
            PathBuf::from("Recording.ctcursor"),
            encoder,
        )
    }

    fn eventually(condition: impl Fn() -> bool) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            if condition() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    fn disk_full() -> RecorderError {
        std::io::Error::other("disk full").into()
    }

    #[test]
    fn an_encoder_error_is_noticed_while_recording() {
        let recorder = session(|_| encoding_result(12, Err(disk_full()), Ok(())));
        assert!(eventually(|| recorder.has_failed()));
        assert_eq!(recorder.output(), Path::new("Recording.mkv"));
        let err = recorder.stop().unwrap_err();
        assert_eq!(err.to_string(), "disk full");
        assert!(
            matches!(err, RecorderError::Interrupted { frames: 12, error } if matches!(*error, RecorderError::Io(_)))
        );
    }

    #[test]
    fn encoding_errors_tell_how_many_pictures_were_written() {
        let frames = |result: Result<u64, RecorderError>| match result {
            Ok(_) => panic!("an error was expected"),
            Err(RecorderError::Interrupted { frames, .. }) => frames,
            Err(err) => panic!("no picture count: {err}"),
        };
        assert_eq!(encoding_result(30, Ok(()), Ok(())).unwrap(), 30);
        // The encoder failed before the first picture: the file has nothing to show.
        assert_eq!(frames(encoding_result(0, Err(disk_full()), Ok(()))), 0);
        assert_eq!(
            frames(encoding_result(7, Err(disk_full()), Err(disk_full()))),
            7
        );
        // Writing the end of the file failed after a normal stop.
        assert_eq!(frames(encoding_result(90, Ok(()), Err(disk_full()))), 90);
    }

    #[test]
    fn a_running_encoder_has_not_failed() {
        let recorder = session(|stop| {
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(2));
            }
            Ok(42)
        });
        std::thread::sleep(Duration::from_millis(50));
        assert!(!recorder.has_failed());
        assert_eq!(recorder.stop().unwrap().frames, 42);
    }

    #[test]
    fn a_lost_capture_is_reported_after_pending_encoder_frames_finish() {
        for cause in [Some("display geometry changed"), None] {
            let finished = Arc::new(AtomicBool::new(false));
            let finished_worker = finished.clone();
            let mut recorder = session(move |stop| {
                while !stop.load(Ordering::Acquire) {
                    std::thread::yield_now();
                }
                // The common writer's shutdown completes its pending streams here.
                finished_worker.store(true, Ordering::Release);
                Ok(42)
            });
            recorder.grabber = ScreenGrabber::ended(cause);
            assert!(
                recorder.has_failed(),
                "an ended screen worker cannot repeat its last frame forever"
            );
            let error = recorder.stop().unwrap_err();
            assert!(
                finished.load(Ordering::Acquire),
                "capture failure must still join the encoder"
            );
            assert!(matches!(
                &error,
                RecorderError::Interrupted { frames: 42, .. }
            ));
            if let Some(cause) = cause {
                assert!(error.to_string().contains(cause));
            }
        }
    }

    /// A camera that never answers: its thread is left behind after a while.
    struct Unresponsive;

    impl crate::webcam::FrameSource for Unresponsive {
        fn mode(&self) -> crate::webcam::CameraMode {
            crate::webcam::CameraMode {
                width: 64,
                height: 48,
                rate: FrameRate::FPS_30,
                format: crate::webcam::CameraFormat::Nv12,
            }
        }

        fn next_frame(&mut self) -> Result<Option<crate::CameraFrame>, WebcamError> {
            std::thread::sleep(Duration::from_secs(3));
            Ok(None)
        }
    }

    #[test]
    fn the_screen_stops_without_waiting_for_the_webcam() {
        let (stopped_tx, stopped_rx) = std::sync::mpsc::channel();
        let mut recorder = session(move |stop| {
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(2));
            }
            let _ = stopped_tx.send(Instant::now());
            Ok(3)
        });
        let camera = Webcam::from_source(|| Ok(Box::new(Unresponsive)));
        recorder.webcam = Some(camera);
        recorder.webcam_error = Some(WebcamError::NoPicture);
        std::thread::sleep(Duration::from_millis(50));
        let recording = recorder.stop().unwrap();
        let returned = Instant::now();
        // Releasing the camera takes its time: a camera that does not respond is waited
        // for a second before it is left behind. The screen stopped before that, not
        // after it (however long a busy machine took for either).
        let waited_after = returned - stopped_rx.recv().unwrap();
        assert!(
            waited_after >= Duration::from_millis(500),
            "the screen ran on until {waited_after:?} before the stop returned"
        );
        assert_eq!(recording.frames, 3);
        assert_eq!(recording.webcam_error, Some(WebcamError::NoPicture));
    }

    #[test]
    fn presses_on_hidden_windows_are_left_out_with_their_releases() {
        use MouseButton::{Left, Right};
        let mut presses = HiddenPresses::default();
        // A click on the recording bar, released after leaving it.
        assert!(!presses.keep(Left, true, true));
        assert!(!presses.keep(Left, false, false));
        // A click on recorded content, released over the bar.
        assert!(presses.keep(Left, true, false));
        assert!(presses.keep(Left, false, true));
        // Buttons are tracked separately.
        assert!(!presses.keep(Right, true, true));
        assert!(presses.keep(Left, true, false));
        assert!(presses.keep(Left, false, false));
        assert!(!presses.keep(Right, false, false));
        // A release without a press (pressed before the recording started) is kept.
        assert!(presses.keep(Right, false, false));
    }

    #[test]
    #[ignore = "records the screen"]
    fn a_cursor_log_that_cannot_be_created_starts_no_encoder() {
        let dir = std::env::temp_dir().join(format!("ct-capture-{}", std::process::id()));
        let output = dir.join("blocked.mkv");
        // A folder where the cursor log belongs makes creating the log fail.
        std::fs::create_dir_all(output.with_extension(ct_brand_cursor_ext())).unwrap();
        let display = win::monitors().remove(0);
        let result = Recorder::start(RecordingSettings {
            source: CaptureSource::Monitor(display.index),
            fps: 30,
            microphone: None,
            system_audio: false,
            keystrokes: false,
            hardware_encoding: false,
            webcam: None,
            output: output.clone(),
        });
        assert!(matches!(result, Err(RecorderError::Io(_))));
        // A started encoder would have created the video file (and kept writing it).
        assert!(!output.exists(), "no encoder is left running");
        let _ = std::fs::remove_dir_all(dir);
    }
}
