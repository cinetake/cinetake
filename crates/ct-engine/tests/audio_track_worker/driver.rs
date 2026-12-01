//! Test-only waiting and teardown around the public nonblocking source API.
use std::sync::Arc;
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::{Duration, Instant};

use ct_engine::audio_levels::worker::{EnvelopeLookup, LevelWorker, Lookup, SpectrumLookup};
use ct_engine::audio_levels::{
    AnalysisConfig, AnalysisSource, EnvelopeWindow, SpectrumSnapshot, StereoPeak,
};
use ct_model::{Project, Time};

const DEADLINE: Duration = Duration::from_secs(30);

pub(super) struct Running {
    worker: Option<LevelWorker>,
    wake: Receiver<()>,
}

impl Running {
    pub fn new(project: Arc<Project>, source: AnalysisSource, config: AnalysisConfig) -> Self {
        let (notify, wake) = sync_channel(1);
        let repaint = Arc::new(move || {
            let _ = notify.try_send(());
        });
        Self {
            worker: Some(LevelWorker::spawn_with_source(project, source, config, repaint).unwrap()),
            wake,
        }
    }

    pub fn worker(&self) -> &LevelWorker {
        self.worker.as_ref().unwrap()
    }

    fn wait<T>(&self, at: Time, mut read: impl FnMut() -> Option<T>) -> T {
        let deadline = Instant::now() + DEADLINE;
        loop {
            if let Some(value) = read() {
                return value;
            }
            assert!(Instant::now() < deadline, "lookup did not finish at {at:?}");
            // Repaint need not fire for each prefetched bucket. This does not
            // change demand or make an old source publication acceptable.
            let _ = self.wake.recv_timeout(Duration::from_millis(10));
        }
    }

    pub fn peak(&self, at: Time) -> StereoPeak {
        self.wait(at, || match self.worker().lookup(at) {
            Lookup::Ready(peak) => Some(peak),
            Lookup::Pending => None,
            Lookup::Failed(error) => panic!("unexpected peak failure at {at:?}: {error:?}"),
        })
    }

    pub fn window(&self, at: Time) -> EnvelopeWindow {
        self.wait(at, || match self.worker().lookup_window(at) {
            EnvelopeLookup::Ready(window) => Some(window),
            EnvelopeLookup::Pending => None,
            EnvelopeLookup::Failed(error) => {
                panic!("unexpected window failure at {at:?}: {error:?}")
            }
        })
    }

    pub fn spectrum_status(&self, at: Time) -> SpectrumLookup {
        self.wait(at, || match self.worker().lookup_spectrum(at) {
            SpectrumLookup::Pending => None,
            value => Some(value),
        })
    }

    pub fn spectrum(&self, at: Time) -> SpectrumSnapshot {
        match self.spectrum_status(at) {
            SpectrumLookup::Ready(snapshot) => snapshot,
            other => panic!("unexpected spectrum failure at {at:?}: {other:?}"),
        }
    }

    pub fn finish(mut self) {
        assert!(
            self.close(),
            "generated-media source worker did not finish after Stop"
        );
    }

    fn close(&mut self) -> bool {
        let Some(worker) = self.worker.take() else {
            return true;
        };
        worker.stop();
        let deadline = Instant::now() + DEADLINE;
        while !worker.is_finished() && Instant::now() < deadline {
            let _ = self.wake.recv_timeout(Duration::from_millis(2));
        }
        let finished = worker.is_finished();
        drop(worker);
        finished
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // Test teardown waits for native resource release before the owned fixture
        // is removed, including while unwinding. Production Drop never joins.
        if !self.close() {
            eprintln!("generated-media source worker exceeded its cleanup deadline");
        }
    }
}
