//! Real cache side effects after a local metadata wait; no user media or devices.
use super::*;
use crate::media_cache::{observation::Event, transaction::Stage};
use std::sync::atomic::{AtomicBool, Ordering};

const WATCHDOG: Duration = Duration::from_secs(10);

struct Task<T>(Option<JoinHandle<T>>);
impl<T> Task<T> {
    fn new() -> Self {
        Self(None)
    }
    fn finish(&mut self) -> T {
        self.0.take().unwrap().join().expect("owned cache worker")
    }
}
impl<T> Drop for Task<T> {
    fn drop(&mut self) {
        if let Some(thread) = self.0.take() {
            let _ = thread.join();
        }
    }
}

struct Release(Option<Sender<()>>);
impl Release {
    fn send(&mut self) {
        if let Some(sender) = self.0.take() {
            let _ = sender.send(());
        }
    }
}
impl Drop for Release {
    fn drop(&mut self) {
        self.send();
    }
}

fn wait_for(events: &Receiver<Event>, expected: Event) {
    let deadline = std::time::Instant::now() + WATCHDOG;
    loop {
        let event = events
            .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
            .expect("actual cache ownership boundary");
        if event == expected {
            break;
        }
    }
}

#[test]
fn stale_prune_after_local_wait_preserves_actual_owned_asset_bytes() {
    changed_request_preserves_owned_bytes(Stage::Prune, false);
}

#[test]
fn stale_initial_admission_after_local_wait_preserves_actual_owned_asset_bytes() {
    changed_request_preserves_owned_bytes(Stage::Initial, false);
}

#[test]
fn cancelled_initial_admission_after_local_wait_preserves_actual_owned_asset_bytes() {
    changed_request_preserves_owned_bytes(Stage::Initial, true);
}

fn changed_request_preserves_owned_bytes(stage: Stage, cancel: bool) {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    cache
        .waveform(&fixture.source, 1, 100, || waveform(7))
        .unwrap();
    let before: Vec<_> = storage::owned_assets(&fixture.config)
        .unwrap()
        .into_iter()
        .map(|(_, path, _)| {
            let bytes = fs::read(&path).unwrap();
            (path, bytes)
        })
        .collect();
    assert!(!before.is_empty(), "a real persisted asset must be at risk");
    let source_before = fs::read(&fixture.source).unwrap();
    let mut smaller = fixture.config.clone();
    smaller.max_bytes = 128;
    {
        // Model a previously accepted small configuration without scheduling an
        // unrelated configure-prune that would itself reclaim the test asset.
        let mut current = cache.config.lock().unwrap();
        current.epoch += 1;
        current.value = Some(smaller);
    }
    let (observed, events) = mpsc::channel();
    cache.set_observer(Arc::new(move |event| {
        let _ = observed.send(event);
    }));
    let mut task = Task::new();
    let stop = Arc::new(AtomicBool::new(false));
    // Declared after Task, so unwinding releases the mutex before joining it.
    let writer = cache.writes.lock().unwrap();
    let worker_cache = cache.clone();
    let worker_stop = stop.clone();
    let source = fixture.source.clone();
    let info = fixture.info.clone();
    task.0 = Some(std::thread::spawn(move || match stage {
        Stage::Prune => worker_cache.prune_proxies(),
        Stage::Initial => worker_cache
            .proxy_video(
                &source,
                &info,
                0,
                None,
                &|| worker_stop.load(Ordering::Acquire),
                |_| panic!("rejected admission must not encode"),
            )
            .map(|_| false),
        _ => unreachable!(),
    }));
    wait_for(&events, Event::LocalWait(stage));
    if cancel {
        stop.store(true, Ordering::Release);
    } else {
        let mut current = cache.config.lock().unwrap();
        current.epoch += 1;
        current.value = Some(fixture.config.clone());
    }
    drop(writer);
    let result = task.finish();
    for (path, bytes) in before {
        assert_eq!(
            fs::read(&path).ok().as_deref(),
            Some(bytes.as_slice()),
            "a stale or cancelled transaction must not reclaim current owned data: {}",
            path.display()
        );
    }
    assert_eq!(fs::read(&fixture.source).unwrap(), source_before);
    assert_eq!(
        result,
        Err(if cancel {
            Failure::Cancelled
        } else {
            Failure::Stale
        })
    );
}

#[test]
fn cancelled_invalid_hit_wait_keeps_the_closed_corrupt_bundle_unchanged() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let ready = fixture.generate(&cache, None);
    let video = ready.path.clone();
    let directory = video.parent().unwrap().to_path_buf();
    let length = fs::metadata(&video).unwrap().len() as usize;
    drop(ready);
    // Only this test's closed generated cache file is damaged. Matching length
    // makes native open fail after the ordinary manifest checks have succeeded.
    fs::write(&video, vec![0; length]).unwrap();
    let before: Vec<_> = fs::read_dir(&directory)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            let bytes = fs::read(&path).unwrap();
            (path, bytes)
        })
        .collect();
    let source_before = fs::read(&fixture.source).unwrap();
    let cancelled = Arc::new(AtomicBool::new(false));
    let (observed, events) = mpsc::channel();
    let (resume, held) = mpsc::channel();
    let held = std::sync::Mutex::new(held);
    cache.set_observer(Arc::new(move |event| {
        let _ = observed.send(event);
        if event == Event::InvalidHit {
            let _ = held.lock().unwrap().recv_timeout(WATCHDOG);
        }
    }));
    let mut task = Task::new();
    let mut release = Release(Some(resume));
    let worker_cache = cache.clone();
    let source = fixture.source.clone();
    let info = fixture.info.clone();
    let stop = cancelled.clone();
    task.0 = Some(std::thread::spawn(move || {
        worker_cache.proxy_video(
            &source,
            &info,
            0,
            None,
            &|| stop.load(Ordering::Acquire),
            |_| panic!("invalid hit must not regenerate during this attempt"),
        )
    }));
    wait_for(&events, Event::InvalidHit);
    let writer = cache.writes.lock().unwrap();
    release.send();
    wait_for(&events, Event::LocalWait(Stage::RetireInvalid));
    cancelled.store(true, Ordering::Release);
    drop(writer);
    let result = task.finish();
    for (path, bytes) in before {
        assert_eq!(
            fs::read(&path).ok().as_deref(),
            Some(bytes.as_slice()),
            "cancelled invalid-hit retirement must preserve its owned bundle"
        );
    }
    assert!(!directory.join("retired").exists());
    assert_eq!(fs::read(&fixture.source).unwrap(), source_before);
    assert!(matches!(result, Err(Failure::Cancelled)));
}
