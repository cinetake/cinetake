use super::*;
use std::thread::ThreadId;

const WAIT: Duration = Duration::from_secs(3);
// Longer than every outer observation deadline; explicit releases own cleanup.
const SOURCE_WAIT: Duration = Duration::from_secs(12);
pub(super) const WATCHDOG: Duration = Duration::from_millis(500);

pub(super) fn unique_key(label: &str) -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    format!(
        "generated-device-{label}-{}",
        NEXT.fetch_add(1, Ordering::SeqCst)
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Failure {
    None,
    OpenError,
    OpenPanic,
    ReadError,
    ReadPanic,
}

#[derive(Default)]
struct Ledger {
    active: AtomicBool,
    attempts: AtomicUsize,
    opens: AtomicUsize,
    drops: AtomicUsize,
    collisions: AtomicUsize,
    tags: Mutex<Vec<&'static str>>,
    dropped_on: Mutex<Vec<(ThreadId, ThreadId)>>,
}

#[derive(Clone, Default)]
pub(super) struct Factory(Arc<Ledger>);

impl Factory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open(&self, key: &str, tag: &'static str, failure: Failure, hold_drop: bool) -> Request {
        let ledger = self.0.clone();
        let pixels = Arc::new([97, 97, 97, 255].repeat(4));
        let source_pixels = pixels.clone();
        let (attempted_tx, attempted) = mpsc::channel();
        let (read_tx, read_entered) = mpsc::channel();
        let (read_release_tx, read_release) = mpsc::channel();
        let (drop_tx, drop_entered) = mpsc::channel();
        let (drop_release_tx, drop_release) = mpsc::channel();
        let camera = Webcam::from_device_source(key, move || {
            ledger.attempts.fetch_add(1, Ordering::SeqCst);
            ledger.tags.lock().unwrap().push(tag);
            let _ = attempted_tx.send(());
            if failure == Failure::OpenError {
                return Err(WebcamError::Disconnected);
            }
            if failure == Failure::OpenPanic {
                panic!("generated camera factory panic");
            }
            if ledger.active.swap(true, Ordering::SeqCst) {
                ledger.collisions.fetch_add(1, Ordering::SeqCst);
                return Err(WebcamError::Device(
                    "generated exclusive device is busy".into(),
                ));
            }
            ledger.opens.fetch_add(1, Ordering::SeqCst);
            Ok(Box::new(Source {
                ledger,
                pixels: source_pixels,
                first: true,
                failure,
                read_entered: Some(read_tx),
                read_release,
                drop_entered: drop_tx,
                drop_release: hold_drop.then_some(drop_release),
                opened_on: std::thread::current().id(),
            }) as Box<dyn FrameSource>)
        });
        Request {
            camera,
            pixels,
            attempted,
            read_entered,
            drop_entered,
            release_read: Some(read_release_tx),
            release_drop: Some(drop_release_tx),
        }
    }

    pub fn attempts(&self) -> usize {
        self.0.attempts.load(Ordering::SeqCst)
    }
    pub fn drops(&self) -> usize {
        self.0.drops.load(Ordering::SeqCst)
    }
    pub fn tags(&self) -> Vec<&'static str> {
        self.0.tags.lock().unwrap().clone()
    }

    pub fn assert_released(&self, sources: usize) {
        assert_eq!(self.0.opens.load(Ordering::SeqCst), sources);
        assert_eq!(self.drops(), sources);
        assert_eq!(
            self.0.collisions.load(Ordering::SeqCst),
            0,
            "even a failed Busy factory entry is forbidden"
        );
        assert!(!self.0.active.load(Ordering::SeqCst));
        let dropped = self.0.dropped_on.lock().unwrap();
        assert_eq!(dropped.len(), sources);
        for (opened, released) in &*dropped {
            assert_eq!(
                opened, released,
                "source teardown stays on its opening worker"
            );
            assert_ne!(*released, std::thread::current().id());
        }
    }
}

pub(super) struct Request {
    pub camera: Webcam,
    pixels: Arc<Vec<u8>>,
    pub attempted: mpsc::Receiver<()>,
    read_entered: mpsc::Receiver<()>,
    drop_entered: mpsc::Receiver<()>,
    release_read: Option<mpsc::Sender<()>>,
    release_drop: Option<mpsc::Sender<()>>,
}

impl Request {
    pub fn request_stop(&self) {
        self.camera.shared.stop.store(true, Ordering::Relaxed);
    }
    pub fn finished(&self) -> bool {
        self.camera
            .thread
            .as_ref()
            .is_none_or(|thread| thread.is_finished())
    }

    pub fn wait_finished(&self) -> bool {
        let deadline = Instant::now() + WAIT;
        while !self.finished() && Instant::now() < deadline {
            std::thread::yield_now();
        }
        self.finished()
    }

    pub fn running(&self) -> bool {
        let deadline = Instant::now() + WAIT;
        loop {
            match self.camera.state() {
                CameraState::Running { .. }
                    if self
                        .camera
                        .latest()
                        .is_some_and(|frame| Arc::ptr_eq(&frame.bgra, &self.pixels)) =>
                {
                    return true;
                }
                CameraState::Failed(_) | CameraState::Stopped => return false,
                CameraState::Opening | CameraState::Running { .. } => {}
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::yield_now();
        }
    }

    pub fn hold_teardown(&mut self) -> bool {
        let read = self.read_entered.recv_timeout(WAIT).is_ok();
        self.request_stop();
        self.release_read();
        read && self.drop_entered.recv_timeout(WAIT).is_ok()
    }

    pub fn wait_teardown(&self) -> bool {
        self.drop_entered.recv_timeout(WAIT).is_ok()
    }

    fn release_read(&mut self) {
        if let Some(send) = self.release_read.take() {
            let _ = send.send(());
        }
    }

    pub fn release_teardown(&mut self) {
        if let Some(send) = self.release_drop.take() {
            let _ = send.send(());
        }
    }

    pub fn stop_and_wait(&mut self) -> bool {
        self.request_stop();
        self.release_read();
        self.release_teardown();
        let finished = self.wait_finished();
        if finished && let Some(thread) = self.camera.thread.take() {
            let _ = thread.join();
        }
        finished
    }
}

impl Drop for Request {
    fn drop(&mut self) {
        self.request_stop();
        self.release_read();
        self.release_teardown();
    }
}

struct Source {
    ledger: Arc<Ledger>,
    pixels: Arc<Vec<u8>>,
    first: bool,
    failure: Failure,
    read_entered: Option<mpsc::Sender<()>>,
    read_release: mpsc::Receiver<()>,
    drop_entered: mpsc::Sender<()>,
    drop_release: Option<mpsc::Receiver<()>>,
    opened_on: ThreadId,
}

impl FrameSource for Source {
    fn mode(&self) -> CameraMode {
        CameraMode {
            width: 2,
            height: 2,
            rate: FrameRate::FPS_30,
            format: CameraFormat::Rgb,
        }
    }

    fn next_frame(&mut self) -> Result<Option<CameraFrame>, WebcamError> {
        if std::mem::take(&mut self.first) {
            return Ok(Some(CameraFrame {
                bgra: self.pixels.clone(),
                width: 2,
                height: 2,
                captured: Instant::now(),
                sequence: 0,
            }));
        }
        if self.failure == Failure::ReadError {
            return Err(WebcamError::Disconnected);
        }
        if self.failure == Failure::ReadPanic {
            panic!("generated camera read panic");
        }
        if let Some(send) = self.read_entered.take() {
            let _ = send.send(());
        }
        self.read_release
            .recv_timeout(WAIT)
            .map_err(|_| WebcamError::Stopped)?;
        Ok(None)
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        let _ = self.drop_entered.send(());
        if let Some(release) = &self.drop_release {
            let _ = release.recv_timeout(SOURCE_WAIT);
        }
        self.ledger.active.store(false, Ordering::SeqCst);
        self.ledger.drops.fetch_add(1, Ordering::SeqCst);
        self.ledger
            .dropped_on
            .lock()
            .unwrap()
            .push((self.opened_on, std::thread::current().id()));
    }
}
