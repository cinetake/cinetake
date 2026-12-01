//! A generated camera with independently held opening and read barriers.

use super::*;
use ct_capture::CameraFrame;
use ct_capture::webcam::{CameraFormat, FrameSource};
use ct_model::FrameRate;
use std::thread::ThreadId;
use std::time::Instant;

const SOURCE_WAIT: Duration = Duration::from_secs(12);

pub(super) struct Pending {
    pub entered: mpsc::Receiver<ThreadId>,
    pub held: mpsc::Receiver<()>,
    pub continued: mpsc::Receiver<()>,
    pub dropped: mpsc::Receiver<(ThreadId, ThreadId)>,
    pub pixels: Arc<Vec<u8>>,
    pub reads: Arc<AtomicUsize>,
    pub drops: Arc<AtomicUsize>,
    open: Option<mpsc::Sender<()>>,
    read: Option<mpsc::Sender<()>>,
    last: Option<mpsc::Sender<()>>,
}

impl Pending {
    pub fn new() -> (Webcam, Self) {
        let (entered_tx, entered) = mpsc::channel();
        let (held_tx, held) = mpsc::channel();
        let (continued_tx, continued) = mpsc::channel();
        let (dropped_tx, dropped) = mpsc::channel();
        let (open_tx, open) = mpsc::channel();
        let (read_tx, read) = mpsc::channel();
        let (last_tx, last) = mpsc::channel();
        // A fresh allocation identifies this source even when pictures look alike.
        let pixels = Arc::new([23, 71, 193, 255].repeat(4));
        let source_pixels = pixels.clone();
        let reads = Arc::new(AtomicUsize::new(0));
        let source_reads = reads.clone();
        let drops = Arc::new(AtomicUsize::new(0));
        let source_drops = drops.clone();
        let camera = Webcam::from_source(move || {
            let opened_on = std::thread::current().id();
            let _ = entered_tx.send(opened_on);
            let _ = open.recv_timeout(SOURCE_WAIT);
            Ok(Box::new(TaggedSource {
                pixels: source_pixels,
                reads: source_reads,
                drops: source_drops,
                opened_on,
                held: held_tx,
                continued: continued_tx,
                dropped: dropped_tx,
                read,
                last,
            }) as Box<dyn FrameSource>)
        });
        (
            camera,
            Self {
                entered,
                held,
                continued,
                dropped,
                pixels,
                reads,
                drops,
                open: Some(open_tx),
                read: Some(read_tx),
                last: Some(last_tx),
            },
        )
    }

    pub fn release_open(&mut self) {
        release(&mut self.open);
    }

    pub fn release_read(&mut self) {
        release(&mut self.read);
    }

    pub fn finish_release(&mut self) {
        self.release_open();
        self.release_read();
        release(&mut self.last);
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.finish_release();
    }
}

fn release(sender: &mut Option<mpsc::Sender<()>>) {
    if let Some(sender) = sender.take() {
        let _ = sender.send(());
    }
}

struct TaggedSource {
    pixels: Arc<Vec<u8>>,
    reads: Arc<AtomicUsize>,
    drops: Arc<AtomicUsize>,
    opened_on: ThreadId,
    held: mpsc::Sender<()>,
    continued: mpsc::Sender<()>,
    dropped: mpsc::Sender<(ThreadId, ThreadId)>,
    read: mpsc::Receiver<()>,
    last: mpsc::Receiver<()>,
}

impl FrameSource for TaggedSource {
    fn mode(&self) -> CameraMode {
        CameraMode {
            width: 2,
            height: 2,
            rate: FrameRate::FPS_30,
            format: CameraFormat::Rgb,
        }
    }

    fn next_frame(&mut self) -> Result<Option<CameraFrame>, WebcamError> {
        match self.reads.fetch_add(1, Ordering::SeqCst) {
            0 => Ok(Some(CameraFrame {
                bgra: self.pixels.clone(),
                width: 2,
                height: 2,
                captured: Instant::now(),
                sequence: 0,
            })),
            1 => {
                let _ = self.held.send(());
                let _ = self.read.recv_timeout(SOURCE_WAIT);
                Ok(None)
            }
            _ => {
                let _ = self.continued.send(());
                let _ = self.last.recv_timeout(SOURCE_WAIT);
                Err(WebcamError::Stopped)
            }
        }
    }
}

impl Drop for TaggedSource {
    fn drop(&mut self) {
        self.drops.fetch_add(1, Ordering::SeqCst);
        let _ = self
            .dropped
            .send((self.opened_on, std::thread::current().id()));
    }
}
