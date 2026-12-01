use super::*;
use crossbeam_channel::{Receiver, Sender};

pub struct Hold {
    events: Receiver<Event>,
    queued: Sender<()>,
    locked: Sender<()>,
    done: Receiver<()>,
    finished: bool,
}

impl Hold {
    pub fn configure(fixture: &mut Fixture, delay: bool) -> Self {
        let cache = fixture.library.proxy_cache();
        let epoch = cache.proxy_epoch().unwrap() + 1;
        let (tx, events) = crossbeam_channel::unbounded();
        let (queued, start) = crossbeam_channel::bounded(1);
        let (locked, release) = crossbeam_channel::bounded(1);
        let (finished, done) = crossbeam_channel::bounded(1);
        cache.set_observer(Arc::new(move |event| {
            match event {
                Event::PruneQueued(value)
                | Event::PruneLocked(value)
                | Event::PruneFinished(value)
                    if value != epoch =>
                {
                    return;
                }
                _ => {}
            }
            let _ = tx.send(event);
            match event {
                Event::PruneQueued(_) if delay => await_release(&start),
                Event::PruneLocked(_) => await_release(&release),
                Event::PruneFinished(_) => finished.send(()).unwrap(),
                _ => {}
            }
        }));
        fixture
            .library
            .configure_cache(Some(crate::media_cache::CacheConfig {
                directory: fixture.directory.path().join("controlled-cache"),
                max_bytes: 4 * 1024 * 1024,
            }));
        let out = Self {
            events,
            queued,
            locked,
            done,
            finished: false,
        };
        out.until(|event| matches!(event, Event::PruneQueued(_)));
        if !delay {
            out.until(|event| matches!(event, Event::PruneLocked(_)));
        }
        out
    }

    pub fn until(&self, predicate: impl Fn(Event) -> bool) -> Event {
        let deadline = Instant::now() + WAIT;
        loop {
            let event = self
                .events
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .expect("actual cache ownership event");
            if predicate(event) {
                return event;
            }
        }
    }

    pub fn contended(&self, stage: Stage) -> Event {
        self.until(|event| {
            matches!(event,
            Event::LocalWait(actual) | Event::Rejected(actual, std::io::ErrorKind::WouldBlock)
            if actual == stage)
        })
    }

    pub fn start_prune(&self) {
        self.queued.send(()).unwrap();
        self.until(|event| matches!(event, Event::PruneLocked(_)));
    }

    pub fn release(&mut self) {
        let _ = self.queued.try_send(());
        let _ = self.locked.try_send(());
        if !self.finished {
            self.done
                .recv_timeout(WAIT)
                .expect("configure prune completed after dropping both guards");
            self.finished = true;
        }
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let _ = self.queued.try_send(());
            let _ = self.locked.try_send(());
            if !self.finished {
                let _ = self.done.recv_timeout(WAIT);
            }
        } else {
            self.release();
        }
    }
}

fn await_release(receiver: &Receiver<()>) {
    match receiver.recv_timeout(WAIT) {
        Ok(()) | Err(crossbeam_channel::RecvTimeoutError::Disconnected) => {}
        Err(error) => panic!("test owner did not release the artificial hold: {error}"),
    }
}

/// Created before Hold: unwind releases maintenance before joining our worker.
#[derive(Default)]
pub struct Managed(pub Manager);
impl Drop for Managed {
    fn drop(&mut self) {
        self.0.cancel();
        if let Some(job) = self.0.job.take() {
            let _ = job.thread.join();
        }
    }
}

pub struct NativeGate {
    entered: Receiver<()>,
    release: Sender<()>,
}
impl NativeGate {
    pub fn new() -> (Self, impl Fn(ct_media::proxy::Progress) + Send + 'static) {
        let (tx, entered) = crossbeam_channel::bounded(1);
        let (release, rx) = crossbeam_channel::bounded(1);
        let first = AtomicBool::new(true);
        (Self { entered, release }, move |_| {
            if first.swap(false, Ordering::SeqCst) {
                tx.send(()).unwrap();
                await_release(&rx);
            }
        })
    }
    pub fn wait(&self) {
        self.entered.recv_timeout(WAIT).unwrap();
    }
    pub fn release(&self) {
        let _ = self.release.try_send(());
    }
}
impl Drop for NativeGate {
    fn drop(&mut self) {
        self.release();
    }
}

pub struct Worker<T>(pub Option<std::thread::JoinHandle<T>>);
impl<T> Default for Worker<T> {
    fn default() -> Self {
        Self(None)
    }
}
impl<T> Worker<T> {
    pub fn finish(&mut self) -> T {
        self.0.take().unwrap().join().unwrap()
    }
}
impl<T> Drop for Worker<T> {
    fn drop(&mut self) {
        if let Some(job) = self.0.take() {
            let _ = job.join();
        }
    }
}

pub type NativeJob = Worker<Result<crate::media_cache::proxy::Ready, Failure>>;
