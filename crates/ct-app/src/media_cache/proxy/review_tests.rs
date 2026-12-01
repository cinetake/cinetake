//! Independent generated-media cache controls. No devices or user media.
use super::*;
use ct_media::{MediaWriter, RateControl, VideoSettings, Waveform};
use ct_model::{FrameRate, Time};
use std::cell::Cell;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

mod side_effects;

struct Fixture {
    source: PathBuf,
    info: MediaInfo,
    config: CacheConfig,
    _directory: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("source.mkv");
        let mut writer = MediaWriter::create(
            &source,
            Some(&VideoSettings {
                encoder: "ffv1".into(),
                width: 32,
                height: 24,
                frame_rate: FrameRate::new(100, 1),
                rate: RateControl::Quality(0),
                keyframe_interval: Some(1),
                preset: None,
            }),
            None,
            &[],
        )
        .unwrap();
        for shade in [30, 70, 110, 150] {
            writer
                .write_video(&[shade, shade, shade, 255].repeat(32 * 24), 32, 24)
                .unwrap();
        }
        writer.finish().unwrap();
        let info = ct_media::probe(&source).unwrap();
        let config = CacheConfig {
            directory: directory.path().join("cache"),
            max_bytes: 2 * 1024 * 1024,
        };
        Self {
            source,
            info,
            config,
            _directory: directory,
        }
    }
    fn cache(&self) -> MediaCache {
        configured(&self.config)
    }
    fn generate(&self, cache: &MediaCache, ticket: Option<&RefreshTicket>) -> Ready {
        cache
            .proxy_video(&self.source, &self.info, 0, ticket, &|| false, |_| {})
            .unwrap()
    }
}

fn configured(config: &CacheConfig) -> MediaCache {
    // As in the existing cache fixtures, avoid an unrelated detached configure
    // prune. Real file admission/generation/reuse/prune operations remain intact.
    let cache = MediaCache::default();
    cache.config.lock().unwrap().value = Some(config.clone());
    cache
}

fn assert_picture(ready: &Ready, source: &Path) {
    let mut decoder =
        ct_media::proxy::ProxyDecoder::open(&ready.path, ready.index.clone()).unwrap();
    let picture = decoder.frame_at(Time::from_millis(20)).unwrap().unwrap();
    let mut original = ct_media::VideoDecoder::open(source, Some(0)).unwrap();
    let expected = original.frame_at(Time::from_millis(20)).unwrap().unwrap();
    assert_eq!(picture.pts, Time::from_millis(20));
    assert_eq!((picture.width, picture.height), (32, 24));
    assert!(
        picture.rgba == expected.rgba,
        "proxy preserves the actual encoded source pixels"
    );
    assert!(picture.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
}

fn waveform(value: u8) -> Result<Waveform, String> {
    Ok(Waveform {
        buckets_per_second: 100,
        peaks: vec![value; 100],
    })
}

#[test]
fn shared_refresh_ticket_reuses_one_bundle_and_new_refresh_selects_new_identity() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let ticket = cache.refresh_ticket(&fixture.source);
    cache
        .waveform_with_ticket(&fixture.source, 1, 100, Some(&ticket), || waveform(7))
        .unwrap();
    let first = fixture.generate(&cache, Some(&ticket));
    let first_bytes = fs::read(&first.path).unwrap();
    let calls = Cell::new(0);
    let second = cache
        .proxy_video(
            &fixture.source,
            &fixture.info,
            0,
            Some(&ticket),
            &|| false,
            |_| calls.set(calls.get() + 1),
        )
        .unwrap();
    assert_eq!(calls.get(), 0, "a true disk hit must not generate pictures");
    assert_eq!(first.path, second.path);
    assert_eq!(
        first.index.encode().unwrap(),
        second.index.encode().unwrap()
    );
    let independent = fixture.cache();
    let third = independent
        .proxy_video(&fixture.source, &fixture.info, 0, None, &|| false, |_| {
            panic!("an independent cache owner must reuse the persisted bundle")
        })
        .unwrap();
    assert_eq!(first.path, third.path);
    let fresh = cache.refresh_ticket(&fixture.source);
    let replaced = fixture.generate(&cache, Some(&fresh));
    assert_ne!(
        first.path, replaced.path,
        "explicit refresh must rotate even unchanged metadata"
    );
    assert_eq!(
        fs::read(&first.path).unwrap(),
        first_bytes,
        "held old reader stays intact"
    );
    assert_picture(&first, &fixture.source);
    assert_picture(&replaced, &fixture.source);
    assert_eq!(
        cache
            .waveform_with_ticket(&fixture.source, 1, 100, Some(&fresh), || waveform(9))
            .unwrap()
            .peaks[0],
        9
    );
}

#[test]
fn removal_from_an_independent_owner_retires_before_the_last_reader_releases() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let ready = fixture.generate(&cache, None);
    let path = ready.path.clone();
    let second = fixture.cache();
    second
        .remove_proxy_videos(&fixture.source, &fixture.info, None, &|| false)
        .unwrap();
    assert!(path.exists());
    assert!(path.parent().unwrap().join(RETIRED).is_file());
    assert!(
        second.prune_proxies().unwrap(),
        "leased retirement remains pending"
    );
    assert_picture(&ready, &fixture.source);
    drop(ready);
    assert!(!second.prune_proxies().unwrap());
    assert!(
        !path.parent().unwrap().exists(),
        "only the final lease release permits cleanup"
    );
    assert!(fixture.source.is_file());
}

#[test]
fn a_lower_budget_refuses_a_new_hit_but_does_not_destroy_the_existing_reader() {
    let fixture = Fixture::new();
    let ready = fixture.generate(&fixture.cache(), None);
    let path = ready.path.clone();
    let mut smaller = fixture.config.clone();
    smaller.max_bytes = 128;
    let second = configured(&smaller);
    let result = second.proxy_video(&fixture.source, &fixture.info, 0, None, &|| false, |_| {
        panic!("a rejected acquisition must not start encoding")
    });
    assert!(
        matches!(result, Err(Failure::Budget)),
        "new acquisition exceeds the current shared byte budget"
    );
    assert!(path.parent().unwrap().join(RETIRED).is_file());
    assert_picture(&ready, &fixture.source);
    drop(ready);
    assert!(!second.prune_proxies().unwrap());
    assert!(!path.parent().unwrap().exists());
}

#[test]
fn malformed_owners_and_foreign_children_are_never_reclamation_authority() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let ready = fixture.generate(&cache, None);
    let owned = ready.path.parent().unwrap().to_path_buf();
    let foreign_child = owned.join("keep-me.txt");
    fs::write(&foreign_child, b"not a proxy component").unwrap();
    let foreign_bundle = namespace(&fixture.config).join(format!("b-{}", "x".repeat(24)));
    fs::create_dir(&foreign_bundle).unwrap();
    fs::write(foreign_bundle.join(LEASE), b"CTLEASE1").unwrap();
    fs::write(foreign_bundle.join(OWNER), b"not a valid owner header").unwrap();
    let source_before = fs::read(&fixture.source).unwrap();
    cache
        .remove_proxy_videos(&fixture.source, &fixture.info, None, &|| false)
        .unwrap();
    drop(ready);
    assert!(
        !cache.prune_proxies().unwrap(),
        "permanently foreign-blocked cleanup must not poll forever"
    );
    assert_eq!(fs::read(&foreign_child).unwrap(), b"not a proxy component");
    assert!(
        owned.join(VIDEO).is_file(),
        "do not partially delete a bundle containing foreign entries"
    );
    assert_eq!(
        fs::read(foreign_bundle.join(OWNER)).unwrap(),
        b"not a valid owner header"
    );
    assert_eq!(fs::read(foreign_bundle.join(LEASE)).unwrap(), b"CTLEASE1");
    assert_eq!(fs::read(&fixture.source).unwrap(), source_before);
}

struct Held {
    entered: Receiver<()>,
    release: Option<Sender<()>>,
    worker: Option<JoinHandle<Result<Ready, Failure>>>,
}

impl Held {
    fn launch(cache: MediaCache, source: PathBuf, info: MediaInfo) -> Self {
        let (entered, observed) = mpsc::channel();
        let (release, blocked) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let mut first = true;
            cache.proxy_video(&source, &info, 0, None, &|| false, |_| {
                if first {
                    first = false;
                    entered.send(()).unwrap();
                    blocked.recv().unwrap();
                }
            })
        });
        Self {
            entered: observed,
            release: Some(release),
            worker: Some(worker),
        }
    }
    fn finish(mut self) -> Result<Ready, Failure> {
        let _ = self.release.take().unwrap().send(());
        self.worker
            .take()
            .unwrap()
            .join()
            .expect("generated proxy worker")
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        if let Some(release) = self.release.take() {
            let _ = release.send(());
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[test]
fn held_generation_reserves_capacity_across_independent_proxy_and_asset_writers() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let held = Held::launch(cache, fixture.source.clone(), fixture.info.clone());
    assert!(
        held.entered.recv_timeout(Duration::from_secs(10)).is_ok(),
        "real encoding reached progress"
    );
    let competitor = fixture.cache();
    let second = competitor.proxy_video(&fixture.source, &fixture.info, 0, None, &|| false, |_| {
        panic!("a second generation must not oversubscribe the held reservation")
    });
    let first_wave = competitor
        .waveform(&fixture.source, 1, 100, || waveform(3))
        .unwrap();
    let second_wave = competitor
        .waveform(&fixture.source, 1, 100, || waveform(8))
        .unwrap();
    let bundles = inventory(&fixture.config).unwrap();
    let reservations: u64 = bundles.iter().map(|b| b.accounted).sum();
    let active = bundles.iter().filter(|b| b.active()).count();
    drop(bundles);
    let ready = held.finish().unwrap();
    assert!(
        matches!(second, Err(Failure::Budget)),
        "native work must release the global lock, but retain its reservation"
    );
    assert_eq!(
        (first_wave.peaks[0], second_wave.peaks[0]),
        (3, 8),
        "ordinary cache writes cannot steal reserved bytes"
    );
    assert_eq!(active, 1);
    assert!(reservations > HEADER_RESERVE && reservations <= fixture.config.max_bytes);
    assert_picture(&ready, &fixture.source);
    // Once finalized, account actual bytes: the same ordinary asset now persists.
    competitor
        .waveform(&fixture.source, 1, 100, || waveform(11))
        .unwrap();
    assert_eq!(
        competitor
            .waveform(&fixture.source, 1, 100, || panic!(
                "post-finalization disk hit"
            ))
            .unwrap()
            .peaks[0],
        11
    );
}

#[test]
fn fresh_cache_reports_small_budget_and_active_lock_without_mislabeling_source_change() {
    let fixture = Fixture::new();
    let mut tiny = fixture.config.clone();
    tiny.max_bytes = 128;
    let cache = configured(&tiny);
    assert!(matches!(
        cache.proxy_video(
            &fixture.source,
            &fixture.info,
            0,
            None,
            &|| false,
            |_| panic!("a rejected request never enters native work")
        ),
        Err(Failure::Budget)
    ));
    let cache = fixture.cache();
    let lock = budget::acquire(&fixture.config).unwrap();
    let busy = cache.proxy_video(&fixture.source, &fixture.info, 0, None, &|| false, |_| {
        panic!("a busy cache never enters native work")
    });
    drop(lock);
    assert!(matches!(busy, Err(Failure::Busy)));
}

#[cfg(windows)]
#[test]
fn failed_video_removal_keeps_ownership_until_retry_can_reclaim_the_bundle() {
    use std::os::windows::fs::OpenOptionsExt;
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let ready = fixture.generate(&cache, None);
    let path = ready.path.clone();
    let directory = path.parent().unwrap().to_path_buf();
    drop(ready);
    // Share reads and writes, deliberately omit FILE_SHARE_DELETE. No decoder is
    // open: this simulates an unrelated process briefly blocking reclamation.
    let blocker = OpenOptions::new()
        .read(true)
        .share_mode(3)
        .open(&path)
        .unwrap();
    let result = cache.remove_proxy_videos(&fixture.source, &fixture.info, None, &|| false);
    let video_retained = path.is_file();
    let owner_retained = directory.join(OWNER).is_file();
    let lease_retained = directory.join(LEASE).is_file();
    drop(blocker);
    // Release the actual filesystem blocker before assertions or fixture teardown.
    assert!(matches!(result, Err(Failure::Storage(_))));
    assert!(
        video_retained && owner_retained && lease_retained,
        "failed payload deletion must preserve its ownership and lease authority"
    );
    assert!(!cache.prune_proxies().unwrap());
    assert!(
        !directory.exists(),
        "a later prune can identify and reclaim the remainder"
    );
    assert!(fixture.source.is_file());
}

#[test]
fn corrupted_closed_cache_hit_is_retired_and_next_generation_recovers_from_original() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let ready = fixture.generate(&cache, None);
    let bad_path = ready.path.clone();
    let original = fs::read(&fixture.source).unwrap();
    let length = fs::metadata(&bad_path).unwrap().len() as usize;
    drop(ready);
    // This is an owned generated cache file, never the original or an active
    // reader. Preserve length so manifest/index structure still passes validation.
    fs::write(&bad_path, vec![0; length]).unwrap();
    let failed = cache.proxy_video(&fixture.source, &fixture.info, 0, None, &|| false, |_| {
        panic!("the first failed hit is retired before an explicit retry")
    });
    assert!(matches!(failed, Err(Failure::Generation(_))));
    assert!(
        !bad_path.exists(),
        "closed failed hit is no longer eligible for a future cache lookup"
    );
    let recovered = fixture.generate(&cache, None);
    assert_ne!(recovered.path, bad_path);
    assert_picture(&recovered, &fixture.source);
    assert_eq!(fs::read(&fixture.source).unwrap(), original);
}
mod diagnostic_guards;
mod initial_ticket;
mod pending_guards;
mod retry_authority;
mod retry_publication;
