//! Actual token publication followed by real housekeeping lock failure.
//! Requires only the cfg(test) RevisionPublished observation at that boundary.
use super::*;
use crate::media_cache::observation::Event;
use std::sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
};

#[test]
fn published_refresh_token_survives_failed_housekeeping_without_second_rotation() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let ticket = cache.refresh_ticket(&fixture.source);
    let path = revision::path(&fixture.config, &fixture.source.canonicalize().unwrap());
    assert!(!path.exists());
    let source_before = fs::read(&fixture.source).unwrap();
    let published = Arc::new(Mutex::new(None::<Vec<u8>>));
    let external = Arc::new(Mutex::new(None::<budget::Guard>));
    let rotations = Arc::new(AtomicUsize::new(0));
    let seen = published.clone();
    let held = external.clone();
    let count = rotations.clone();
    let config = fixture.config.clone();
    let marker = path.clone();
    cache.set_observer(Arc::new(move |event| {
        if event == Event::RevisionPublished {
            let index = count.fetch_add(1, Ordering::SeqCst);
            if index == 0 {
                // The event is after real persist returned and its disk guard
                // dropped. No callback into preparation or the local writer.
                *seen.lock().unwrap() = Some(fs::read(&marker).unwrap());
                *held.lock().unwrap() = Some(budget::acquire(&config).unwrap());
            }
        }
    }));
    let first = cache
        .waveform_with_ticket(&fixture.source, 17, 100, Some(&ticket), || waveform(7))
        .unwrap();
    assert_eq!(first.peaks, vec![7; 100]);
    assert_eq!(
        rotations.load(Ordering::SeqCst),
        1,
        "actual source revision was published"
    );
    assert!(external.lock().unwrap().is_some());
    let marker_before = published.lock().unwrap().take().unwrap();
    assert_eq!(fs::read(&path).unwrap(), marker_before);
    // The real housekeeping operation observes this independent disk lock.
    assert_eq!(
        storage::prune(&fixture.config).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    drop(external.lock().unwrap().take());

    let calls = Cell::new(0);
    let result = cache.proxy_video(
        &fixture.source,
        &fixture.info,
        0,
        Some(&ticket),
        &|| false,
        |_| {
            calls.set(calls.get() + 1);
        },
    );
    let failure = result.as_ref().err().cloned();
    if let Ok(ready) = &result {
        assert_picture(ready, &fixture.source);
    }
    drop(result);
    assert_eq!(
        fs::read(&path).unwrap(),
        marker_before,
        "an already published token is authority even if its housekeeping failed"
    );
    assert_eq!(
        rotations.load(Ordering::SeqCst),
        1,
        "explicit Generate must reuse published authority, never rotate it again"
    );
    assert_eq!(fs::read(&fixture.source).unwrap(), source_before);
    assert!(
        failure.is_none(),
        "actual proxy generation can use the retained token after the lock releases: {failure:?}"
    );
    assert_eq!(
        calls.get(),
        4,
        "the generated four-frame source was processed once"
    );
}
