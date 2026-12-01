//! Test-only waits around the public worker; production remains nonjoining.
use ct_engine::audio_levels::worker::{LevelWorker, SpectrumLookup};
use ct_engine::audio_levels::{AnalysisConfig, SpectrumSnapshot};
use ct_model::{Project, Time};
use std::sync::{
    Arc,
    mpsc::{Receiver, sync_channel},
};
use std::time::{Duration, Instant};

const DEADLINE: Duration = Duration::from_secs(30);
pub struct Running {
    worker: Option<LevelWorker>,
    wake: Receiver<()>,
}
impl Running {
    pub fn new(project: Arc<Project>, config: AnalysisConfig) -> Self {
        let (notify, wake) = sync_channel(1);
        let worker = LevelWorker::spawn_with_config(
            project,
            config,
            Arc::new(move || {
                let _ = notify.try_send(());
            }),
        )
        .unwrap();
        Self {
            worker: Some(worker),
            wake,
        }
    }
    pub fn worker(&self) -> &LevelWorker {
        self.worker.as_ref().unwrap()
    }
    pub fn status(&self, at: Time) -> SpectrumLookup {
        let deadline = Instant::now() + DEADLINE;
        loop {
            match self.worker().lookup_spectrum(at) {
                SpectrumLookup::Pending => {
                    assert!(
                        Instant::now() < deadline,
                        "spectrum did not finish at {at:?}"
                    );
                    let _ = self.wake.recv_timeout(Duration::from_millis(10));
                }
                status => return status,
            }
        }
    }
    pub fn spectrum(&self, at: Time) -> SpectrumSnapshot {
        match self.status(at) {
            SpectrumLookup::Ready(snapshot) => snapshot,
            other => panic!("unexpected spectrum status at {at:?}: {other:?}"),
        }
    }
    pub fn finish(mut self) {
        assert!(self.close(), "spectrum worker did not stop");
    }
    fn close(&mut self) -> bool {
        let Some(worker) = self.worker.take() else {
            return true;
        };
        worker.stop();
        let deadline = Instant::now() + DEADLINE;
        while !worker.is_finished() && Instant::now() < deadline {
            std::thread::yield_now();
        }
        worker.is_finished()
    }
}
impl Drop for Running {
    fn drop(&mut self) {
        if !self.close() {
            eprintln!("generated spectrum worker exceeded cleanup deadline");
        }
    }
}
