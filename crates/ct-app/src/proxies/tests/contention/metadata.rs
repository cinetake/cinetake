//! Actual configured-prune contention; independent owners retain disk Busy.
use super::hold::Worker;
use super::*;
use crate::media_cache::{CacheConfig, MediaCache, proxy::Ready};
use ct_media::proxy::ProxyDecoder;

fn generate(fixture: &Fixture) -> Ready {
    let request = fixture.request(1);
    fixture
        .library
        .proxy_cache()
        .proxy_video(
            &request.path,
            &request.info,
            0,
            request.refresh.as_ref(),
            &|| false,
            |_| {},
        )
        .unwrap()
}

fn assert_picture(fixture: &Fixture, decoder: &mut ProxyDecoder, millis: i64) {
    let at = ct_model::Time::from_millis(millis);
    let actual = decoder.frame_at(at).unwrap().unwrap();
    let mut original =
        ct_media::VideoDecoder::open(&fixture.project.media[0].path, Some(0)).unwrap();
    let expected = original.frame_at(at).unwrap().unwrap();
    assert_eq!((actual.pts, actual.width, actual.height), (at, 64, 48));
    assert!(
        actual.rgba == expected.rgba,
        "retained proxy pixels match the independently decoded original"
    );
}

#[test]
fn actual_local_prune_serializes_remove_without_revoking_the_native_reader() {
    let mut fixture = Fixture::new();
    let source_before = std::fs::read(&fixture.project.media[0].path).unwrap();
    let mut worker = Worker::default();
    // The real configure worker is queued, but has not acquired either lock.
    let mut hold = Hold::configure(&mut fixture, true);
    let ready = generate(&fixture);
    let directory = ready.path.parent().unwrap().to_path_buf();
    let mut reader = ProxyDecoder::open(&ready.path, ready.index.clone()).unwrap();
    assert_picture(&fixture, &mut reader, 10);
    hold.start_prune();
    let cache = fixture.library.proxy_cache();
    let request = fixture.request(1);
    worker.0 = Some(std::thread::spawn(move || {
        cache.remove_proxy_videos(
            &request.path,
            &request.info,
            request.refresh.as_ref(),
            &|| false,
        )
    }));
    let observed = hold.contended(Stage::Remove);
    let retained_before_release = ready.path.is_file() && !directory.join("retired").exists();
    hold.release();
    let removed = worker.finish();
    assert!(
        removed.is_ok(),
        "same-owner Remove: {removed:?}; observed {observed:?}"
    );
    assert_eq!(observed, Event::LocalWait(Stage::Remove));
    assert!(
        retained_before_release,
        "waiting Remove must not retire or delete its bundle"
    );
    assert!(directory.join("retired").is_file());
    assert!(ready.path.is_file());
    assert_picture(&fixture, &mut reader, 40);
    assert!(fixture.library.proxy_cache().prune_proxies().unwrap());
    drop(reader);
    drop(ready);
    assert!(!fixture.library.proxy_cache().prune_proxies().unwrap());
    assert!(
        !directory.exists(),
        "last reader release permits owned cleanup"
    );
    assert_eq!(
        std::fs::read(&fixture.project.media[0].path).unwrap(),
        source_before
    );
    fixture.close(Manager::default());
}

#[test]
fn actual_local_prune_serializes_retired_cleanup_while_the_reader_remains_live() {
    let mut fixture = Fixture::new();
    let mut worker = Worker::default();
    let mut hold = Hold::configure(&mut fixture, true);
    let ready = generate(&fixture);
    let directory = ready.path.parent().unwrap().to_path_buf();
    let mut reader = ProxyDecoder::open(&ready.path, ready.index.clone()).unwrap();
    assert_picture(&fixture, &mut reader, 10);
    let request = fixture.request(1);
    let cache = fixture.library.proxy_cache();
    cache
        .remove_proxy_videos(
            &request.path,
            &request.info,
            request.refresh.as_ref(),
            &|| false,
        )
        .unwrap();
    assert!(directory.join("retired").is_file());
    hold.start_prune();
    let worker_cache = cache.clone();
    worker.0 = Some(std::thread::spawn(move || worker_cache.prune_proxies()));
    let observed = hold.contended(Stage::Prune);
    hold.release();
    let pruned = worker.finish();
    assert_eq!(
        pruned,
        Ok(true),
        "active retired bundle remains pending; observed {observed:?}"
    );
    assert_eq!(observed, Event::LocalWait(Stage::Prune));
    assert!(ready.path.is_file());
    assert_picture(&fixture, &mut reader, 40);
    drop(reader);
    drop(ready);
    assert_eq!(cache.prune_proxies(), Ok(false));
    assert!(!directory.exists());
    fixture.close(Manager::default());
}

#[test]
fn independent_cache_owner_keeps_busy_for_generate_remove_and_prune() {
    let mut fixture = Fixture::new();
    let mut worker = Worker::default();
    let mut hold = Hold::configure(&mut fixture, true);
    let ready = generate(&fixture);
    let mut reader = ProxyDecoder::open(&ready.path, ready.index.clone()).unwrap();
    let independent = MediaCache::default();
    let (observed, events) = crossbeam_channel::unbounded();
    independent.set_observer(Arc::new(move |event| {
        let _ = observed.send(event);
    }));
    independent.configure(Some(CacheConfig {
        directory: fixture.directory.path().join("controlled-cache"),
        max_bytes: 4 * 1024 * 1024,
    }));
    // Complete this distinct owner's own maintenance before holding the first
    // owner's actual file lock. No fake cache configuration or fabricated Ready.
    let deadline = Instant::now() + WAIT;
    loop {
        let event = events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap();
        if matches!(event, Event::PruneFinished(1)) {
            break;
        }
    }
    assert!(
        independent.local_available(),
        "separate owners do not share the local mutex"
    );
    hold.start_prune();
    let request = fixture.request(1);
    let progress = Arc::new(AtomicUsize::new(0));
    let count = progress.clone();
    let (completed, done) = crossbeam_channel::bounded(1);
    worker.0 = Some(std::thread::spawn(move || {
        let generated =
            independent.proxy_video(&request.path, &request.info, 0, None, &|| false, |_| {
                count.fetch_add(1, Ordering::SeqCst);
            });
        let removed =
            independent.remove_proxy_videos(&request.path, &request.info, None, &|| false);
        let pruned = independent.prune_proxies();
        let _ = completed.send(());
        (generated, removed, pruned)
    }));
    // Release before joining or asserting, even if an erroneous blocking file
    // lock prevents the independent operation from completing while held.
    let completed_while_held = done.recv_timeout(Duration::from_secs(2)).is_ok();
    hold.release();
    let (generated, removed, pruned) = worker.finish();
    assert!(
        completed_while_held,
        "independent disk contention remains nonblocking Busy"
    );
    assert!(matches!(generated, Err(Failure::Busy)));
    assert_eq!(removed, Err(Failure::Busy));
    assert_eq!(pruned, Err(Failure::Busy));
    assert_eq!(progress.load(Ordering::SeqCst), 0);
    let rejected: Vec<_> = events
        .try_iter()
        .filter_map(|event| match event {
            Event::Rejected(stage, std::io::ErrorKind::WouldBlock) => Some(stage),
            _ => None,
        })
        .collect();
    assert_eq!(rejected, [Stage::Initial, Stage::Remove, Stage::Prune]);
    assert!(!ready.path.parent().unwrap().join("retired").exists());
    assert_picture(&fixture, &mut reader, 40);
    drop(reader);
    drop(ready);
    fixture.close(Manager::default());
}
