//! Webcam recordings from synthetic cameras: the same timestamp, pause and encoding path
//! as a real camera, without needing one.

use std::cell::Cell;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Once, OnceLock};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use ct_capture::webcam::{CameraFormat, FrameSource, WebcamError};
use ct_capture::{CameraFrame, CameraMode, CameraState, RecordingClock, Webcam, WebcamRecorder};
use ct_media::VideoDecoder;
use ct_model::media::stream_title;
use ct_model::{FrameRate, Time};

const SIZE: [u32; 2] = [320, 240];

fn out(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("webcam");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    let _ = std::fs::remove_file(&path);
    path
}

/// Pictures dropped because the encoder was behind: by camera thread, with their
/// capture times. The queue to the encoder is short, so a camera in real time drops
/// pictures while the machine keeps the encoder from running (opening the file alone
/// can take long enough), and its thread logs each one.
static DROPPED: Mutex<Vec<(ThreadId, Instant)>> = Mutex::new(Vec::new());

thread_local! {
    /// The capture time of the picture a synthetic camera delivered last on this thread:
    /// the one its camera thread logs as dropped.
    static DELIVERED: Cell<Option<Instant>> = const { Cell::new(None) };
}

struct DropLog;

impl log::Log for DropLog {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Debug
    }

    fn log(&self, record: &log::Record) {
        if record.args().to_string() == "webcam encoder behind"
            && let Some(captured) = DELIVERED.get()
        {
            let thread = std::thread::current().id();
            DROPPED.lock().unwrap().push((thread, captured));
        }
    }

    fn flush(&self) {}
}

/// The thread a synthetic camera runs on: tells how many of its pictures were dropped.
#[derive(Clone, Default)]
struct CameraThread(Arc<OnceLock<ThreadId>>);

impl CameraThread {
    /// Its pictures taken `during` these instants that were dropped.
    fn dropped(&self, during: Range<Instant>) -> usize {
        let Some(id) = self.0.get() else {
            return 0;
        };
        let dropped = DROPPED.lock().unwrap();
        dropped
            .iter()
            .filter(|(thread, captured)| thread == id && during.contains(captured))
            .count()
    }
}

/// A camera delivering 30 pictures per second in real time: a gray level that counts
/// the pictures up. Each picture carries the instant it was due as its capture time,
/// like a camera's own timestamps: when its thread runs late on a busy machine, the
/// pictures come late but keep their times. It can start late, hold back its pictures
/// from a given one on until it is let go, and fail after a number of pictures.
struct Synthetic {
    /// When picture 0 is due; picture n follows n thirtieths of a second later.
    start: Instant,
    start_delay: Duration,
    index: u64,
    fail_after: Option<u64>,
    /// The picture held back, and what lets it go.
    held: Option<(u64, Arc<AtomicBool>)>,
}

impl Synthetic {
    /// A camera that starts after `start_delay`.
    fn camera(start_delay: Duration, fail_after: Option<u64>) -> (Webcam, CameraThread) {
        Self::with(start_delay, fail_after, None)
    }

    /// A camera that delivers `first` pictures, then waits until the returned flag is
    /// set, and goes on from then as if it had started then (after `start_delay`).
    /// Held at 0 it sends nothing before a recording has subscribed.
    fn held(
        first: u64,
        start_delay: Duration,
        fail_after: Option<u64>,
    ) -> (Webcam, Arc<AtomicBool>, CameraThread) {
        let go = Arc::new(AtomicBool::new(false));
        let (camera, thread) = Self::with(start_delay, fail_after, Some((first, go.clone())));
        (camera, go, thread)
    }

    fn with(
        start_delay: Duration,
        fail_after: Option<u64>,
        held: Option<(u64, Arc<AtomicBool>)>,
    ) -> (Webcam, CameraThread) {
        static LOG: Once = Once::new();
        LOG.call_once(|| {
            log::set_logger(&DropLog).expect("no other logger in these tests");
            log::set_max_level(log::LevelFilter::Debug);
        });
        let thread = CameraThread::default();
        let on = thread.clone();
        let camera = Webcam::from_source(move || {
            // The source is opened on the camera thread.
            let _ = on.0.set(std::thread::current().id());
            Ok(Box::new(Synthetic {
                start: Instant::now() + start_delay,
                start_delay,
                index: 0,
                fail_after,
                held,
            }) as Box<dyn FrameSource>)
        });
        (camera, thread)
    }

    /// How long after picture 0 picture `index` is due.
    fn offset(index: u64) -> Duration {
        Duration::from_nanos(index * 1_000_000_000 / 30)
    }
}

impl FrameSource for Synthetic {
    fn mode(&self) -> CameraMode {
        CameraMode {
            width: SIZE[0],
            height: SIZE[1],
            // As cameras state it.
            rate: FrameRate::new(10_000_000, 333_333),
            format: CameraFormat::Nv12,
        }
    }

    fn next_frame(&mut self) -> Result<Option<CameraFrame>, WebcamError> {
        if Some(self.index) == self.fail_after {
            return Err(WebcamError::Device("unplugged".into()));
        }
        if let Some((first, go)) = &self.held
            && self.index == *first
        {
            if !go.load(Ordering::SeqCst) {
                // No picture yet; the camera thread asks again.
                std::thread::sleep(Duration::from_millis(5));
                return Ok(None);
            }
            self.start = Instant::now() + self.start_delay - Self::offset(self.index);
            self.held = None;
        }
        let due = self.start + Self::offset(self.index);
        let now = Instant::now();
        if due > now {
            std::thread::sleep(due - now);
        }
        let gray = (40 + self.index * 4).min(250) as u8;
        self.index += 1;
        DELIVERED.set(Some(due));
        Ok(Some(CameraFrame {
            bgra: Arc::new([gray, gray, gray, 255].repeat((SIZE[0] * SIZE[1]) as usize)),
            width: SIZE[0],
            height: SIZE[1],
            captured: due,
            sequence: 0,
        }))
    }
}

/// Every decoded picture's time, and the duration the file states.
fn decode(path: &Path) -> (Vec<Time>, Time) {
    let info = ct_media::probe(path).unwrap();
    assert_eq!(info.video.len(), 1);
    assert_eq!(info.video[0].title.as_deref(), Some(stream_title::WEBCAM));
    assert_eq!(
        (info.video[0].width, info.video[0].height),
        (SIZE[0], SIZE[1])
    );
    assert_eq!(info.video[0].frame_rate, Some(FrameRate::FPS_30));
    let mut decoder = VideoDecoder::open(path, None).unwrap();
    let mut times = Vec::new();
    while let Some(frame) = decoder.next_frame().unwrap() {
        times.push(frame.pts);
    }
    (times, info.duration)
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

fn close(a: Time, seconds: f64, tolerance: f64) -> bool {
    (a.as_seconds() - seconds).abs() <= tolerance
}

#[test]
fn a_camera_delivers_previews_and_reports_its_mode() {
    let (camera, _) = Synthetic::camera(Duration::ZERO, None);
    assert!(eventually(|| camera
        .latest()
        .is_some_and(|f| f.sequence >= 3)));
    let CameraState::Running { mode, modes } = camera.state() else {
        panic!("running: {:?}", camera.state());
    };
    assert_eq!((mode.width, mode.height), (SIZE[0], SIZE[1]));
    assert_eq!(modes, [mode]);
    let first = camera.latest().unwrap().sequence;
    assert!(eventually(|| camera.latest().unwrap().sequence > first));
    drop(camera);
}

/// A recording of a synthetic camera.
struct Take {
    recorder: WebcamRecorder,
    clock: RecordingClock,
    camera: CameraThread,
    /// Shortly before the clock started.
    started: Instant,
    /// The moment the clock ran before it was paused for the encoder to open.
    lead: Time,
}

impl Take {
    /// Pictures the encoder had no room for, taken between the start and `until`.
    fn dropped(&self, until: Instant) -> usize {
        self.camera.dropped(self.started..until)
    }
}

/// Starts recording a camera that has not sent a picture yet, then starts the clock
/// and the camera together: the camera's first picture opens the file, and every
/// picture is recorded (unless the encoder falls too far behind, see [`DROPPED`]).
fn record_from_the_first_picture(
    start_delay: Duration,
    fail_after: Option<u64>,
    path: &Path,
) -> Take {
    let (camera, go, thread) = Synthetic::held(0, start_delay, fail_after);
    let clock = RecordingClock::start();
    clock.pause();
    let mut recorder = WebcamRecorder::start(camera, clock.clone(), path.to_owned(), false);
    // The encoder has looked for a picture to open the file with ahead, and found none.
    assert!(recorder.wait_until_ready(Duration::from_secs(5)));
    let lead = clock.now();
    let started = Instant::now();
    clock.resume();
    go.store(true, Ordering::SeqCst);
    Take {
        recorder,
        clock,
        camera: thread,
        started,
        lead,
    }
}

/// Whether a file with `pictures` has as many as a camera at 30 per second takes in
/// `recorded`, plus the last one repeated at the end, give or take a few. Pictures
/// `dropped` because the encoder was behind count as recorded: they may make up for
/// pictures missing, never for pictures too many.
fn about_thirty_a_second(pictures: usize, dropped: usize, recorded: Time) -> bool {
    let expected = recorded.as_seconds() * 30.0 + 1.0;
    pictures as f64 <= expected + 3.0 && (pictures + dropped) as f64 >= expected - 3.0
}

/// Whether pictures `times` stay at most a few slots apart (or as many more as were
/// `dropped`).
fn without_gaps(times: &[Time], dropped: usize) -> bool {
    let slot = FrameRate::FPS_30.frame_duration();
    times
        .windows(2)
        .all(|w| w[1] - w[0] <= slot * (3 + dropped as i64))
}

#[test]
fn a_synthetic_camera_records_a_decodable_file() {
    let path = out("plain.webcam.mkv");
    let take = record_from_the_first_picture(Duration::ZERO, None, &path);
    std::thread::sleep(Duration::from_millis(1000));
    assert_eq!(take.recorder.error(), None);
    let ending = Instant::now();
    let end = take.clock.now();
    let dropped = take.dropped(ending);
    let recording = take.recorder.stop(end);
    assert_eq!(recording.path.as_deref(), Some(path.as_path()));
    assert_eq!(recording.error, None);
    let (times, duration) = decode(&path);
    assert_eq!(times.len() as u64, recording.frames);
    assert!(
        about_thirty_a_second(times.len(), dropped, end),
        "{} pictures ({dropped} dropped) in {end:?}",
        times.len()
    );
    assert_eq!(times[0], Time::ZERO, "the file starts with the recording");
    assert!(times.windows(2).all(|w| w[0] < w[1]));
    assert!(
        close(duration, end.as_seconds(), 0.07),
        "{duration:?} for {end:?}"
    );
}

#[test]
fn pauses_are_left_out_of_the_webcam_file() {
    let path = out("paused.webcam.mkv");
    let take = record_from_the_first_picture(Duration::ZERO, None, &path);
    std::thread::sleep(Duration::from_millis(600));
    take.clock.pause();
    let paused = Instant::now();
    std::thread::sleep(Duration::from_millis(600));
    let resuming = Instant::now();
    take.clock.resume();
    std::thread::sleep(Duration::from_millis(600));
    let ending = Instant::now();
    let end = take.clock.now();
    // Recorded at least the 1.2 s slept outside the pause, and none of the pause
    // (however long the machine took for the rest).
    let outside_pause = take.lead
        + Time::from_seconds((take.started.elapsed() - (resuming - paused)).as_secs_f64());
    assert!(
        end >= Time::from_millis(1200) && end <= outside_pause,
        "{end:?}, {outside_pause:?} outside the pause"
    );
    let dropped = take.dropped(ending);
    let recording = take.recorder.stop(end);
    assert_eq!(recording.error, None);
    let (times, duration) = decode(&path);
    // No picture from the pause: about 36 in 1.2 s, not 54.
    assert!(
        about_thirty_a_second(times.len(), dropped, end),
        "{} pictures ({dropped} dropped) in {end:?}",
        times.len()
    );
    assert!(close(duration, end.as_seconds(), 0.07), "{duration:?}");
    // No gap where the pause was: pictures stay at most a few slots apart.
    assert!(without_gaps(&times, dropped), "a gap in {times:?}");
}

#[test]
fn a_camera_that_starts_late_still_covers_the_whole_recording() {
    let path = out("late.webcam.mkv");
    let delay = Duration::from_millis(400);
    let take = record_from_the_first_picture(delay, None, &path);
    std::thread::sleep(Duration::from_millis(1000));
    let end = take.clock.now();
    let recording = take.recorder.stop(end);
    let (times, duration) = decode(&path);
    assert_eq!(times[0], Time::ZERO, "the first picture fills the start");
    assert!(
        times[1] > Time::from_millis(300),
        "the next one comes at its own time: {:?}",
        times[1]
    );
    assert!(close(duration, end.as_seconds(), 0.07), "{duration:?}");
    // Pictures from the first one on, and the last one repeated at the end: not as
    // many as a camera running from the start would have sent.
    let late = (end.as_seconds() - delay.as_secs_f64()) * 30.0 + 2.0;
    assert!(
        (recording.frames as f64) <= late,
        "{} pictures in {end:?}",
        recording.frames
    );
}

#[test]
fn a_camera_that_fails_keeps_what_it_recorded() {
    let path = out("unplugged.webcam.mkv");
    let take = record_from_the_first_picture(Duration::ZERO, Some(10), &path);
    let unplugged = WebcamError::Device("unplugged".into());
    assert!(eventually(|| take.recorder.error().is_some()));
    assert_eq!(take.recorder.error(), Some(unplugged.clone()));
    std::thread::sleep(Duration::from_millis(500));
    let dropped = take.dropped(Instant::now());
    let recording = take.recorder.stop(take.clock.now());
    assert_eq!(recording.error, Some(unplugged));
    assert_eq!(recording.frames as usize + dropped, 10, "{dropped} dropped");
    let (times, duration) = decode(&path);
    assert_eq!(times.len() as u64, recording.frames);
    // The last picture is not stretched over the time after the failure.
    assert!(duration < Time::from_millis(500), "{duration:?}");
}

#[test]
fn a_camera_that_cannot_be_opened_records_nothing() {
    let path = out("busy.webcam.mkv");
    let camera = Webcam::from_source(|| Err(WebcamError::Device("in use".into())));
    let clock = RecordingClock::start();
    let recorder = WebcamRecorder::start(camera, clock.clone(), path.clone(), true);
    assert!(eventually(|| recorder.error().is_some()));
    assert!(matches!(recorder.camera_state(), CameraState::Failed(_)));
    let recording = recorder.stop(clock.now());
    assert_eq!(recording.path, None);
    assert_eq!(recording.frames, 0);
    assert_eq!(recording.error, Some(WebcamError::Device("in use".into())));
    assert!(!path.exists());
}

#[test]
fn a_discarded_webcam_recording_hands_back_its_file() {
    let path = out("discarded.webcam.mkv");
    let take = record_from_the_first_picture(Duration::ZERO, None, &path);
    // The first picture opens the file and is written before anything else happens.
    assert!(eventually(|| path.exists()));
    assert_eq!(take.recorder.discard().as_deref(), Some(path.as_path()));
    assert!(path.exists(), "removing it is up to the recorder");
    let _ = std::fs::remove_file(path);
}

/// A camera that delivers `pictures` pictures, then nothing (like a capture card
/// without a signal): each wait for a picture ends empty after a while. It counts its
/// waits.
struct GoesQuiet {
    pictures: u32,
    released: Arc<AtomicBool>,
    waits: Arc<AtomicUsize>,
}

impl GoesQuiet {
    fn camera(pictures: u32, released: Arc<AtomicBool>, waits: Arc<AtomicUsize>) -> Webcam {
        Webcam::from_source(move || {
            Ok(Box::new(GoesQuiet {
                pictures,
                released,
                waits,
            }) as Box<dyn FrameSource>)
        })
    }
}

impl FrameSource for GoesQuiet {
    fn mode(&self) -> CameraMode {
        CameraMode {
            width: SIZE[0],
            height: SIZE[1],
            rate: FrameRate::FPS_30,
            format: CameraFormat::Nv12,
        }
    }

    fn next_frame(&mut self) -> Result<Option<CameraFrame>, WebcamError> {
        if self.pictures > 0 {
            self.pictures -= 1;
            return Ok(Some(CameraFrame {
                bgra: Arc::new([90, 90, 90, 255].repeat((SIZE[0] * SIZE[1]) as usize)),
                width: SIZE[0],
                height: SIZE[1],
                captured: Instant::now(),
                sequence: 0,
            }));
        }
        self.waits.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(50));
        Ok(None)
    }
}

impl Drop for GoesQuiet {
    fn drop(&mut self) {
        self.released.store(true, Ordering::SeqCst);
    }
}

#[test]
fn a_camera_that_sends_nothing_is_released_at_once() {
    let released = Arc::new(AtomicBool::new(false));
    let waits = Arc::new(AtomicUsize::new(0));
    let mut camera = GoesQuiet::camera(0, released.clone(), waits.clone());
    assert!(eventually(|| matches!(
        camera.state(),
        CameraState::Running { .. }
    )));
    // The camera waits for its first picture.
    assert!(eventually(|| waits.load(Ordering::SeqCst) > 0));
    let before = waits.load(Ordering::SeqCst);
    camera.stop();
    // Its thread ends after the wait it is in (or one that began just as the stop was
    // asked for), however long a busy machine takes for that, and the device is
    // released: the camera was not left behind as one that does not respond.
    let more = waits.load(Ordering::SeqCst) - before;
    assert!(more <= 1, "{more} more waits for a picture after the stop");
    assert!(released.load(Ordering::SeqCst), "the device is released");
    assert_eq!(camera.state(), CameraState::Stopped, "a stop is no failure");
}

#[test]
fn a_running_camera_has_its_file_opened_before_the_recording_needs_it() {
    let path = out("ready.webcam.mkv");
    // A preview showed a picture; for now the camera sends no other.
    let camera = GoesQuiet::camera(1, Arc::default(), Arc::default());
    assert!(eventually(|| camera.latest().is_some()));
    // The clock waits until the file is ready, as a recording's does.
    let clock = RecordingClock::start();
    clock.pause();
    let mut recorder = WebcamRecorder::start(camera, clock.clone(), path.clone(), false);
    assert!(recorder.wait_until_ready(Duration::from_secs(5)));
    assert!(
        path.exists(),
        "the encoder is open before the recording starts"
    );
    clock.resume();
    // A recording that got no picture leaves no file and says why. The encoder ends
    // without waiting for a picture (none comes): told the end, it removes the file
    // while the camera is still running.
    recorder.end_at(clock.now());
    assert!(eventually(|| !path.exists()), "the empty file stays");
    let recording = recorder.stop(Time::ZERO);
    assert_eq!(recording.path, None);
    assert_eq!(recording.error, Some(WebcamError::NoPicture));
    assert!(!path.exists());
}

#[test]
fn pictures_from_before_the_start_are_left_out() {
    let path = out("waiting.webcam.mkv");
    let (camera, thread) = Synthetic::camera(Duration::ZERO, None);
    assert!(eventually(|| camera.latest().is_some()));
    let clock = RecordingClock::start();
    clock.pause();
    let mut recorder = WebcamRecorder::start(camera, clock.clone(), path.clone(), false);
    assert!(recorder.wait_until_ready(Duration::from_secs(5)));
    // Other encoders still open.
    std::thread::sleep(Duration::from_millis(300));
    let started = Instant::now();
    clock.resume();
    std::thread::sleep(Duration::from_millis(700));
    let ending = Instant::now();
    let end = clock.now();
    let dropped = thread.dropped(started..ending);
    let recording = recorder.stop(end);
    assert_eq!(recording.error, None);
    let (times, duration) = decode(&path);
    assert_eq!(times[0], Time::ZERO);
    // About 21 pictures in 0.7 s, none from the wait.
    assert!(
        about_thirty_a_second(times.len(), dropped, end),
        "{} pictures ({dropped} dropped) in {end:?}",
        times.len()
    );
    assert!(without_gaps(&times, dropped), "a gap in {times:?}");
    assert!(close(duration, end.as_seconds(), 0.07), "{duration:?}");
}

#[test]
fn listing_cameras_never_fails() {
    // This machine may have no camera at all; the list is then empty.
    let cameras = ct_capture::webcam::cameras();
    for camera in &cameras {
        assert!(!camera.id.is_empty() && !camera.name.is_empty());
    }
}

/// A real camera, through Media Foundation:
/// `cargo test -p ct-capture --test webcam -- --ignored --nocapture`
#[cfg(windows)]
#[test]
#[ignore = "needs a camera"]
fn records_the_first_camera() {
    use ct_capture::CameraResolution;
    let cameras = ct_capture::webcam::cameras();
    println!("cameras: {cameras:?}");
    let device = cameras.first().expect("a camera is connected");
    let camera = Webcam::open(
        &device.id,
        CameraResolution::Size {
            width: 1280,
            height: 720,
        },
    );
    assert!(
        eventually(|| camera.latest().is_some()),
        "{:?}",
        camera.state()
    );
    let CameraState::Running { mode, modes } = camera.state() else {
        panic!("{:?}", camera.state());
    };
    println!("recording {mode:?}");
    println!("modes: {:?}", ct_capture::webcam::resolutions(&modes));
    let full_hd: Vec<_> = modes
        .iter()
        .filter(|m| (m.width, m.height) == (1920, 1080))
        .collect();
    println!("1920×1080 modes: {full_hd:?}");
    let path = out("camera.webcam.mkv");
    // As a recording does it: the clock runs once the encoder is open.
    let clock = RecordingClock::start();
    clock.pause();
    let mut recorder = WebcamRecorder::start(camera, clock.clone(), path.clone(), true);
    let opening = Instant::now();
    assert!(recorder.wait_until_ready(Duration::from_secs(5)));
    println!("encoder ready after {:?}", opening.elapsed());
    clock.resume();
    std::thread::sleep(Duration::from_secs(2));
    let end = clock.now();
    let recording = recorder.stop(end);
    println!("{recording:?}");
    assert_eq!(recording.error, None);
    let mut decoder = VideoDecoder::open(&path, None).unwrap();
    let mut times = Vec::new();
    while let Some(frame) = decoder.next_frame().unwrap() {
        times.push(frame.pts.as_seconds());
    }
    let gap = times.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
    println!(
        "first pictures at {:?}, largest gap {gap:.3} s",
        &times[..times.len().min(8)]
    );
    // A camera drops a picture now and then; opening the encoder late cost 0.3-0.6 s.
    assert!(gap < 0.2, "the picture stands still for {gap:.3} s");
    let info = ct_media::probe(&path).unwrap();
    assert_eq!(
        (info.video[0].width, info.video[0].height),
        (mode.width & !1, mode.height & !1)
    );
    assert!(
        close(info.duration, end.as_seconds(), 0.1),
        "{:?}",
        info.duration
    );
    assert!(recording.frames >= 10, "{} pictures", recording.frames);
}
