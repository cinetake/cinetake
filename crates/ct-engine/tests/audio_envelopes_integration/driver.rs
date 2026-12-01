//! Public worker waits are test-only; the production owner stays nonjoining.

use std::sync::{
    Arc,
    mpsc::{Receiver, sync_channel},
};
use std::time::{Duration, Instant};

use ct_engine::audio_levels::worker::{EnvelopeLookup, LevelWorker, Lookup};
use ct_engine::audio_levels::{AnalysisConfig, EnvelopeWindow, StereoPeak};
use ct_model::{Project, Time};

const DEADLINE: Duration = Duration::from_secs(30);

pub struct Running {
    worker: Option<LevelWorker>,
    wake: Receiver<()>,
}

impl Running {
    pub fn new(project: Arc<Project>, config: AnalysisConfig) -> Self {
        let (notify, wake) = sync_channel(1);
        Self {
            worker: Some(
                LevelWorker::spawn_with_config(
                    project,
                    config,
                    Arc::new(move || {
                        let _ = notify.try_send(());
                    }),
                )
                .unwrap(),
            ),
            wake,
        }
    }

    pub fn worker(&self) -> &LevelWorker {
        self.worker.as_ref().unwrap()
    }

    pub fn window(&self, at: Time) -> EnvelopeWindow {
        match self.window_status(at) {
            EnvelopeLookup::Ready(window) => window,
            EnvelopeLookup::Failed(error) => panic!("unexpected window error at {at:?}: {error:?}"),
            EnvelopeLookup::Pending => unreachable!("status wait resolves contention"),
        }
    }

    pub fn window_status(&self, at: Time) -> EnvelopeLookup {
        let deadline = Instant::now() + DEADLINE;
        loop {
            match self.worker().lookup_window(at) {
                EnvelopeLookup::Pending => {
                    assert!(Instant::now() < deadline, "window did not finish at {at:?}");
                    let _ = self.wake.recv_timeout(Duration::from_millis(10));
                }
                status => return status,
            }
        }
    }

    pub fn peak(&self, at: Time) -> StereoPeak {
        let deadline = Instant::now() + DEADLINE;
        loop {
            match self.worker().lookup(at) {
                Lookup::Ready(peak) => return peak,
                Lookup::Failed(error) => panic!("unexpected peak error at {at:?}: {error:?}"),
                Lookup::Pending => {
                    assert!(Instant::now() < deadline, "peak did not finish at {at:?}");
                    let _ = self.wake.recv_timeout(Duration::from_millis(10));
                }
            }
        }
    }

    pub fn finish(mut self) {
        assert!(self.close(), "signed worker did not finish after Stop");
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
        if !self.close() {
            eprintln!("signed worker exceeded its cleanup diagnostic deadline");
        }
    }
}
