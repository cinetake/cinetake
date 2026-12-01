//! Mailbox tests use channel handshakes, never scheduler sleeps.

use std::time::Duration;

use crossbeam_channel::{Receiver, Sender, bounded};
use ct_audio::silence::SilenceSettings;
use ct_media::{AudioTimingEvidence, AudioTimingPrecision};
use ct_model::Time;

use super::*;
use crate::silence_analysis::{Limits, Source};

pub(super) const WAIT: Duration = Duration::from_secs(10);

pub(super) fn recv<T>(receiver: &Receiver<T>) -> T {
    receiver
        .recv_timeout(WAIT)
        .expect("worker handshake timed out")
}

/// A repaint proves publication, but the worker may briefly retake its mailbox.
/// Only non-Pending expectations use this watchdog; contention tests stay direct.
pub(super) fn settled(worker: &Worker, ticket: &Ticket) -> Status {
    let deadline = std::time::Instant::now() + WAIT;
    loop {
        let status = worker.status(ticket);
        if !matches!(status, Status::Pending) {
            return status;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "status did not settle"
        );
        std::thread::yield_now();
    }
}

pub(super) fn request(name: &str) -> Request {
    Request {
        source: Source {
            path: name.into(),
            stream_index: Some(3),
        },
        settings: SilenceSettings {
            threshold_db: -40.0,
            window_frames: 480,
            minimum_frames: 480,
            keep_start_frames: 0,
            keep_end_frames: 0,
        },
        limits: Limits {
            max_frames: 48_000,
            max_candidates: 10,
        },
    }
}

pub(super) fn report(request: &Request) -> Report {
    Report {
        source: request.source.clone(),
        timing: AudioTimingEvidence {
            origin: Time::ZERO,
            end: Time::from_seconds(1.0),
            output_frames: 48_000,
            precision: AudioTimingPrecision::Exact,
            mono_stereo_only: true,
        },
        candidates: Vec::new(),
    }
}

pub(super) struct Harness {
    pub worker: Worker,
    pub notices: Receiver<()>,
    pub finished: Receiver<()>,
}

impl Harness {
    pub fn new(
        analyzer: impl FnMut(&Request, &dyn Fn() -> bool) -> Result<Report, AnalysisError>
        + Send
        + 'static,
    ) -> Self {
        let (notice, notices) = bounded(8);
        Self::with_repaint(
            analyzer,
            Arc::new(move || {
                let _ = notice.try_send(());
            }),
            notices,
        )
    }

    fn with_repaint(
        analyzer: impl FnMut(&Request, &dyn Fn() -> bool) -> Result<Report, AnalysisError>
        + Send
        + 'static,
        repaint: Repaint,
        notices: Receiver<()>,
    ) -> Self {
        let (done, finished) = bounded(1);
        let worker = Worker::start_using(repaint, analyzer, move |work| {
            std::thread::Builder::new().spawn(move || {
                work();
                let _ = done.send(());
            })
        })
        .unwrap();
        Self {
            worker,
            notices,
            finished,
        }
    }

    pub fn stop(self) {
        self.worker.stop();
        recv(&self.finished);
    }
}

#[test]
fn invalid_replacement_preserves_current_ready_result() {
    let harness = Harness::new(|request, _| Ok(report(request)));
    let ticket = harness.worker.request(request("first")).unwrap();
    recv(&harness.notices);
    let Status::Ready(before) = settled(&harness.worker, &ticket) else {
        panic!("not ready")
    };
    let mut invalid = request("invalid");
    invalid.limits.max_frames = 0;
    assert!(matches!(
        harness.worker.request(invalid),
        Err(WorkerError::Analysis(AnalysisError::InvalidLimits))
    ));
    let Status::Ready(after) = settled(&harness.worker, &ticket) else {
        panic!("ready result lost")
    };
    assert!(Arc::ptr_eq(&before, &after));
    assert!(harness.worker.cancel(&ticket));
    assert!(matches!(
        settled(&harness.worker, &ticket),
        Status::Cancelled
    ));
    harness.stop();
}

#[test]
fn analyzer_and_notification_panics_are_contained_and_explicit_retry_works() {
    let (notice, notices) = bounded(8);
    let mut first = true;
    let harness = Harness::with_repaint(
        move |request, _| {
            if std::mem::take(&mut first) {
                panic!("injected analyzer panic");
            }
            Ok(report(request))
        },
        Arc::new(move || {
            let _ = notice.try_send(());
            panic!("injected repaint panic");
        }),
        notices,
    );
    let first = harness.worker.request(request("panic")).unwrap();
    recv(&harness.notices);
    assert!(
        matches!(settled(&harness.worker, &first), Status::Failed(error) if matches!(*error, WorkerError::WorkerFailed))
    );
    let next = harness.worker.request(request("retry")).unwrap();
    recv(&harness.notices);
    assert!(matches!(settled(&harness.worker, &next), Status::Ready(_)));
    assert!(matches!(settled(&harness.worker, &first), Status::Stale));
    harness.stop();
}

#[test]
fn failed_launch_drops_unstarted_work_and_performs_no_analysis() {
    let result = Worker::start_using(
        Arc::new(|| {}),
        |_, _| panic!("unexpected analysis"),
        |_| Err(std::io::Error::other("injected spawn failure")),
    );
    assert!(matches!(result, Err(WorkerError::Spawn(_))));
}

#[test]
fn lookup_contention_is_nonblocking_and_foreign_ticket_is_stale() {
    let harness = Harness::new(|request, _| Ok(report(request)));
    let other = Harness::new(|request, _| Ok(report(request)));
    let ticket = harness.worker.request(request("one")).unwrap();
    recv(&harness.notices);
    let lock = harness.worker.shared.lock();
    assert!(matches!(harness.worker.status(&ticket), Status::Pending));
    drop(lock);
    assert!(matches!(settled(&other.worker, &ticket), Status::Stale));
    assert!(!other.worker.cancel(&ticket));
    other.stop();
    harness.stop();
}

pub(super) struct DropNotice(pub Sender<std::thread::ThreadId>);
impl Drop for DropNotice {
    fn drop(&mut self) {
        let _ = self.0.send(std::thread::current().id());
    }
}
