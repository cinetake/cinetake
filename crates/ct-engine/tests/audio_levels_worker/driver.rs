//! Test-only waiting and cleanup around the public nonblocking worker API.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::{Duration, Instant};

use ct_engine::audio_levels::StereoPeak;
use ct_engine::audio_levels::worker::{LevelWorker, Lookup};
use ct_model::{Project, Time};

const DEADLINE: Duration = Duration::from_secs(30);

pub struct Running {
    worker: Option<LevelWorker>,
    wake: Receiver<()>,
}

impl Running {
    pub fn new(project: Arc<Project>, budget: usize) -> Self {
        let (notify, wake) = sync_channel(1);
        let repaint = Arc::new(move || {
            let _ = notify.try_send(());
        });
        Self {
            worker: Some(LevelWorker::spawn(project, budget, repaint).unwrap()),
            wake,
        }
    }

    pub fn worker(&self) -> &LevelWorker {
        self.worker.as_ref().unwrap()
    }

    pub fn peak(&self, at: Time) -> StereoPeak {
        let deadline = Instant::now() + DEADLINE;
        loop {
            match self.worker().lookup(at) {
                Lookup::Ready(peak) => return peak,
                Lookup::Failed(error) => panic!("unexpected lookup failure at {at:?}: {error:?}"),
                Lookup::Pending => {
                    assert!(Instant::now() < deadline, "lookup did not finish at {at:?}");
                    // Repaint need not fire for every prefetched bucket. Recheck
                    // periodically without demanding that bucket or busy-spinning.
                    let _ = self.wake.recv_timeout(Duration::from_millis(10));
                }
            }
        }
    }

    pub fn completed(&self, minimum: usize) -> usize {
        let deadline = Instant::now() + DEADLINE;
        loop {
            let count = self.worker().completed_buckets();
            if count >= minimum {
                return count;
            }
            assert!(
                Instant::now() < deadline,
                "published prefix did not reach {minimum} buckets"
            );
            let _ = self.wake.recv_timeout(Duration::from_millis(10));
        }
    }

    pub fn finish(mut self) {
        assert!(
            self.close(),
            "generated-media worker did not finish after Stop"
        );
    }

    fn close(&mut self) -> bool {
        let Some(worker) = self.worker.take() else {
            return true;
        };
        worker.stop();
        let deadline = Instant::now() + DEADLINE;
        while !worker.is_finished() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(2));
        }
        let finished = worker.is_finished();
        drop(worker);
        finished
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // Test teardown waits; the production UI owner's Drop must not join.
        // Also signal Stop during assertion unwinding, without double-panicking.
        if !self.close() {
            eprintln!("generated-media worker exceeded the cleanup diagnostic deadline");
        }
    }
}
