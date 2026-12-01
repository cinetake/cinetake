//! A live preview wrapper with only a generated source on its existing worker.

use ct_capture::webcam::{CameraFormat, FrameSource};
use ct_capture::{CameraFrame, CameraMode, Webcam, WebcamError};
use ct_model::FrameRate;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

pub(super) const WAIT: Duration = Duration::from_secs(5);
pub(super) const RETURN_WATCHDOG: Duration = Duration::from_millis(500);

pub(super) struct Release(pub Option<mpsc::Sender<()>>);

impl Drop for Release {
    fn drop(&mut self) {
        if let Some(send) = self.0.take() {
            let _ = send.send(());
        }
    }
}

struct Source {
    pixels: Arc<Vec<u8>>,
    first: bool,
    held: Option<mpsc::Sender<ThreadId>>,
    release: mpsc::Receiver<()>,
    dropped: mpsc::Sender<(ThreadId, ThreadId)>,
    opened_on: ThreadId,
    drops: Arc<AtomicUsize>,
    reads: Arc<AtomicUsize>,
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
        self.reads.fetch_add(1, Ordering::SeqCst);
        if std::mem::take(&mut self.first) {
            return Ok(Some(CameraFrame {
                bgra: self.pixels.clone(),
                width: 2,
                height: 2,
                captured: Instant::now(),
                sequence: 0,
            }));
        }
        if let Some(send) = self.held.take() {
            let _ = send.send(std::thread::current().id());
        }
        self.release
            .recv_timeout(WAIT)
            .map_err(|_| WebcamError::Stopped)?;
        Ok(None)
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        self.drops.fetch_add(1, Ordering::SeqCst);
        let _ = self
            .dropped
            .send((self.opened_on, std::thread::current().id()));
    }
}

pub(super) struct Camera {
    pub camera: Option<Webcam>,
    pub pixels: Arc<Vec<u8>>,
    pub release: Option<Release>,
    pub held: mpsc::Receiver<ThreadId>,
    pub dropped: mpsc::Receiver<(ThreadId, ThreadId)>,
    pub opens: Arc<AtomicUsize>,
    pub drops: Arc<AtomicUsize>,
    pub reads: Arc<AtomicUsize>,
}

impl Camera {
    pub fn new() -> Self {
        let (held_tx, held) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let (dropped_tx, dropped) = mpsc::channel();
        let pixels = Arc::new(vec![37; 16]);
        let opens = Arc::new(AtomicUsize::new(0));
        let drops = Arc::new(AtomicUsize::new(0));
        let reads = Arc::new(AtomicUsize::new(0));
        let source_pixels = pixels.clone();
        let source_opens = opens.clone();
        let source_drops = drops.clone();
        let source_reads = reads.clone();
        let camera = Webcam::from_source(move || {
            source_opens.fetch_add(1, Ordering::SeqCst);
            Ok(Box::new(Source {
                pixels: source_pixels,
                first: true,
                held: Some(held_tx),
                release: release_rx,
                dropped: dropped_tx,
                opened_on: std::thread::current().id(),
                drops: source_drops,
                reads: source_reads,
            }) as Box<dyn FrameSource>)
        });
        Self {
            camera: Some(camera),
            pixels,
            release: Some(Release(Some(release_tx))),
            held,
            dropped,
            opens,
            drops,
            reads,
        }
    }

    pub fn release(&mut self) {
        drop(self.release.take());
    }

    pub fn assert_released_once(&self, worker: ThreadId) {
        let (opened_on, dropped_on) = self.dropped.recv_timeout(WAIT).expect("source releases");
        assert_eq!(opened_on, worker);
        assert_eq!(
            dropped_on, worker,
            "the native source stays on its camera thread"
        );
        assert_ne!(dropped_on, std::thread::current().id());
        assert_eq!(
            self.opens.load(Ordering::SeqCst),
            1,
            "no replacement source is opened"
        );
        assert_eq!(
            self.drops.load(Ordering::SeqCst),
            1,
            "exactly one source is released"
        );
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        // Unwind cannot strand a held generated read, even if a Job assertion fails.
        self.release();
    }
}
