use super::*;
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::{Duration, Instant};

const DEADLINE: Duration = Duration::from_secs(30);

pub(super) struct Running {
    worker: Option<ScopedWorker>,
    wake: Receiver<()>,
}

impl Running {
    pub(super) fn new(manifest: Arc<ScopeManifest>) -> Self {
        let (notify, wake) = sync_channel(1);
        let repaint = Arc::new(move || {
            let _ = notify.try_send(());
        });
        Self {
            worker: Some(ScopedWorker::spawn(manifest, repaint).unwrap()),
            wake,
        }
    }

    pub(super) fn worker(&self) -> &ScopedWorker {
        self.worker.as_ref().unwrap()
    }

    pub(super) fn settled<T>(&self, mut read: impl FnMut() -> ScopedLookup<T>) -> ScopedLookup<T> {
        let deadline = Instant::now() + DEADLINE;
        loop {
            match read() {
                ScopedLookup::Pending => {
                    assert!(
                        Instant::now() < deadline,
                        "scoped worker lookup exceeded the deadline"
                    );
                    // Prefetch and contended completed reads need not emit repaint.
                    let _ = self.wake.recv_timeout(Duration::from_millis(10));
                }
                result => return result,
            }
        }
    }

    pub(super) fn ready<T>(&self, read: impl FnMut() -> ScopedLookup<T>) -> T {
        match self.settled(read) {
            ScopedLookup::Ready(value) => value,
            ScopedLookup::Failed(error) => panic!("unexpected scoped worker failure: {error:?}"),
            ScopedLookup::Pending => unreachable!(),
        }
    }

    pub(super) fn finish(mut self) {
        assert!(self.close(), "scoped worker did not finish cleanup");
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
        if !self.close() {
            eprintln!("generated scoped worker exceeded its cleanup deadline");
        }
    }
}
