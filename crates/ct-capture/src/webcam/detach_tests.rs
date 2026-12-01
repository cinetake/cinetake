//! Synthetic ownership check for abandoning a preview without waiting for its driver.

use super::*;
use std::sync::atomic::AtomicUsize;
use std::sync::mpsc;
use std::thread::ThreadId;

const WATCHDOG: Duration = Duration::from_millis(500);
const CLEANUP_WAIT: Duration = Duration::from_secs(5);

struct HeldSource {
    entered: Option<mpsc::Sender<ThreadId>>,
    release: mpsc::Receiver<()>,
    dropped: mpsc::Sender<(ThreadId, ThreadId)>,
    opened_on: ThreadId,
    drops: Arc<AtomicUsize>,
    reads: Arc<AtomicUsize>,
}

impl FrameSource for HeldSource {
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
        if let Some(entered) = self.entered.take() {
            let _ = entered.send(std::thread::current().id());
        }
        self.release
            .recv_timeout(CLEANUP_WAIT)
            .map_err(|_| WebcamError::Stopped)?;
        Ok(None)
    }
}

impl Drop for HeldSource {
    fn drop(&mut self) {
        self.drops.fetch_add(1, Ordering::SeqCst);
        let _ = self
            .dropped
            .send((self.opened_on, std::thread::current().id()));
    }
}

struct Release(Option<mpsc::Sender<()>>);

impl Drop for Release {
    fn drop(&mut self) {
        if let Some(release) = self.0.take() {
            let _ = release.send(());
        }
    }
}

#[test]
fn abandoning_a_preview_returns_while_its_source_is_held_and_drops_on_its_worker() {
    // The old Drop path waits up to STOP_WAIT before detaching. This deliberately
    // shorter watchdog distinguishes that wait; it is not a timing-free oracle.
    assert!(WATCHDOG < STOP_WAIT);
    let caller = std::thread::current().id();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (dropped_tx, dropped_rx) = mpsc::channel();
    let drops = Arc::new(AtomicUsize::new(0));
    let reads = Arc::new(AtomicUsize::new(0));
    let source_drops = drops.clone();
    let source_reads = reads.clone();
    let release = Release(Some(release_tx));
    let camera = Webcam::from_source(move || {
        Ok(Box::new(HeldSource {
            entered: Some(entered_tx),
            release: release_rx,
            dropped: dropped_tx,
            opened_on: std::thread::current().id(),
            drops: source_drops,
            reads: source_reads,
        }) as Box<dyn FrameSource>)
    });
    // No timeout result is asserted until the controller has released the source.
    let entered = entered_rx.recv_timeout(CLEANUP_WAIT);
    let (returned_tx, returned_rx) = mpsc::channel();
    let (armed_tx, armed_rx) = mpsc::channel();
    let before_release = drops.clone();
    let controller = std::thread::spawn(move || {
        let _ = armed_tx.send(());
        let returned_while_held = returned_rx.recv_timeout(WATCHDOG).is_ok();
        let drops_before_release = before_release.load(Ordering::SeqCst);
        // Also runs on a panic: a failed regression must never strand the source.
        drop(release);
        (returned_while_held, drops_before_release)
    });
    let armed = armed_rx.recv_timeout(CLEANUP_WAIT);
    let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        camera.stop_without_waiting();
    }));
    let _ = returned_tx.send(());
    let controlled = controller.join();
    let released = dropped_rx.recv_timeout(CLEANUP_WAIT);

    // Cleanup and the controller join precede every behavioral assertion, even
    // for a failing synchronous baseline or an unexpected caller-side panic.
    let worker = entered.expect("the synthetic read was held before the stop call");
    armed.expect("the release controller was armed before the stop call");
    let (responsive, drops_before_release) = controlled.expect("release controller");
    let (opened_on, dropped_on) = released.expect("source eventually released");
    assert_eq!(opened_on, worker, "the source stays on its opening worker");
    assert_eq!(dropped_on, worker, "source Drop runs on the camera worker");
    assert_ne!(dropped_on, caller, "source Drop never runs on the caller");
    assert_eq!(drops_before_release, 0, "the driver was still held");
    assert_eq!(drops.load(Ordering::SeqCst), 1, "exactly one source Drop");
    assert_eq!(
        reads.load(Ordering::SeqCst),
        1,
        "stop prevents another read"
    );
    if let Err(panic) = stopped {
        std::panic::resume_unwind(panic);
    }
    assert!(
        responsive,
        "the caller must return before the controller releases the held source"
    );
}
