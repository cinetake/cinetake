use super::*;
use ct_model::{FrameRate, MediaItem, Project};

mod automatic;
mod batch_admission;
mod batch_lifecycle;
mod contention;
mod profiles;
mod rejected_playback;
mod ticket_alias_diagnostics;

struct Fixture {
    directory: tempfile::TempDir,
    project: Project,
    library: MediaLibrary,
    ctx: egui::Context,
}

impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("generated.mkv");
        let mut writer = ct_media::MediaWriter::create(
            &source,
            Some(&ct_media::VideoSettings {
                encoder: "ffv1".into(),
                width: 64,
                height: 48,
                frame_rate: FrameRate::new(100, 1),
                rate: ct_media::RateControl::Quality(0),
                keyframe_interval: Some(1),
                preset: None,
            }),
            None,
            &[],
        )
        .unwrap();
        for value in [30, 60, 90, 120, 150, 180] {
            writer
                .write_video(&[value, 40, 80, 255].repeat(64 * 48), 64, 48)
                .unwrap();
        }
        writer.finish().unwrap();
        let mut project = Project::default();
        project.media.push(MediaItem {
            id: MediaId(1),
            path: source.clone(),
            name: "Generated proxy source".into(),
            info: ct_media::probe(&source).unwrap(),
            cursor: None,
            provenance: None,
        });
        let ctx = egui::Context::default();
        let mut library = MediaLibrary::new_with_cache(
            &ctx,
            Some(crate::media_cache::CacheConfig {
                directory: directory.path().join("cache"),
                max_bytes: 4 * 1024 * 1024,
            }),
        );
        library.reset_for(&project);
        let mut out = Self {
            directory,
            project,
            library,
            ctx,
        };
        out.settle_library();
        out
    }

    fn settle_library(&mut self) {
        let until = Instant::now() + Duration::from_secs(10);
        while self.library.is_busy() || self.library.is_settling() {
            self.library.poll(&self.ctx);
            assert!(
                Instant::now() < until,
                "generated library jobs did not settle"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn request(&self, document: u64) -> Request {
        self.library.proxy_request(document, MediaId(1)).unwrap()
    }

    fn generate(&mut self, manager: &mut Manager, document: u64) {
        manager
            .start(
                self.library.proxy_cache(),
                self.request(document),
                Arc::new(|| {}),
            )
            .unwrap();
        self.finish(manager, document);
        assert!(
            matches!(manager.status(MediaId(1)), Status::Ready { streams: 1, .. }),
            "{:?}",
            manager.status(MediaId(1))
        );
    }

    fn finish(&mut self, manager: &mut Manager, document: u64) {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            self.library.poll(&self.ctx);
            manager.poll(document, &self.library, &self.project);
            if !manager.busy() {
                break;
            }
            assert!(Instant::now() < until, "proxy owner did not retire");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn close(mut self, manager: Manager) {
        self.settle_library();
        drop(manager);
        drop(self.library);
        self.directory.close().unwrap();
    }
}

#[test]
fn generated_proxy_enables_then_toggles_without_model_changes_and_retires_on_reload() {
    let mut fixture = Fixture::new();
    let before = fixture.project.clone();
    let mut manager = Manager::default();
    fixture.generate(&mut manager, 1);
    assert!(manager.enabled(MediaId(1)));
    assert_eq!(manager.ready_streams(MediaId(1)), 1);
    assert!(manager.proxy(MediaId(1), 0).is_some());
    assert!(manager.proxy(MediaId(1), 1).is_none());
    assert!(manager.set_enabled(MediaId(1), false));
    assert!(manager.proxy(MediaId(1), 0).is_none());
    assert_eq!(manager.ready_streams(MediaId(1)), 1);
    assert!(manager.set_enabled(MediaId(1), true));
    assert_eq!(fixture.project, before);
    let old_generation = fixture.request(1).generation;
    fixture
        .library
        .reload_path(&fixture.project, &fixture.project.media[0].path);
    manager.poll(1, &fixture.library, &fixture.project);
    assert_eq!(manager.ready_streams(MediaId(1)), 0);
    assert!(fixture.request(1).generation > old_generation);
    assert!(fixture.request(1).refresh.is_some());
    fixture.settle_library();
    fixture.generate(&mut manager, 1);
    fixture.close(manager);
}

#[test]
fn held_cancel_owns_one_job_until_teardown_and_a_new_document_cannot_adopt_it() {
    let mut fixture = Fixture::new();
    let mut manager = Manager::default();
    let (entered, began) = crossbeam_channel::bounded(1);
    let (release, resume) = crossbeam_channel::bounded(1);
    manager.before_work = Some(Arc::new(move || {
        entered.send(()).unwrap();
        resume
            .recv_timeout(Duration::from_secs(10))
            .expect("release held worker before fixture cleanup");
    }));
    manager
        .start(
            fixture.library.proxy_cache(),
            fixture.request(1),
            Arc::new(|| {}),
        )
        .unwrap();
    let started = began.recv_timeout(Duration::from_secs(5)).is_ok();
    manager.cancel();
    manager.poll(2, &fixture.library, &fixture.project);
    let rejected = matches!(
        manager.start(
            fixture.library.proxy_cache(),
            fixture.request(2),
            Arc::new(|| {})
        ),
        Err(Failure::Busy)
    );
    let cancelling = manager.status(MediaId(1)) == Status::Cancelling;
    release.send(()).unwrap();
    fixture.finish(&mut manager, 2);
    // Release and join precede assertions, even when an owner control regresses.
    assert!(started && rejected && cancelling);
    assert_eq!(manager.status(MediaId(1)), Status::Idle);
    assert_eq!(manager.ready_streams(MediaId(1)), 0);
    manager.before_work = None;
    fixture.generate(&mut manager, 2);
    fixture.close(manager);
}

#[test]
fn removed_project_member_cannot_survive_in_the_library_but_style_edits_can() {
    let mut fixture = Fixture::new();
    let mut manager = Manager::default();
    fixture.generate(&mut manager, 9);
    fixture.project.settings.canvas = [1234, 678];
    manager.poll(9, &fixture.library, &fixture.project);
    assert!(manager.proxy(MediaId(1), 0).is_some());
    let item = fixture.project.media.pop().unwrap();
    assert!(
        fixture.library.get(item.id).is_some(),
        "library intentionally retains removed media"
    );
    manager.poll(9, &fixture.library, &fixture.project);
    assert_eq!(manager.ready_streams(item.id), 0);
    fixture.project.media.push(item);
    manager.poll(9, &fixture.library, &fixture.project);
    assert_eq!(
        manager.ready_streams(MediaId(1)),
        0,
        "undoing removal cannot revive an unvalidated runtime descriptor"
    );
    fixture.generate(&mut manager, 9);
    fixture.library.configure_cache(None);
    manager.poll(9, &fixture.library, &fixture.project);
    assert_eq!(manager.ready_streams(MediaId(1)), 0);
    assert!(matches!(
        manager.start(
            fixture.library.proxy_cache(),
            fixture.request(9),
            Arc::new(|| {})
        ),
        Err(Failure::Disabled)
    ));
    fixture.close(manager);
}

#[test]
fn one_failed_stream_cannot_shift_the_remaining_descriptor_index() {
    let mut fixture = Fixture::new();
    // The first declared stream is unavailable, while original stream 0 is real.
    // A positional zip of successes against the source list silently binds it to 9.
    let mut unavailable = fixture.project.media[0].info.video[0].clone();
    unavailable.index = 9;
    fixture.project.media[0].info.video.insert(0, unavailable);
    fixture.library.reset_for(&fixture.project);
    fixture.settle_library();
    let mut manager = Manager::default();
    fixture.generate(&mut manager, 5);
    assert_eq!(
        manager.status(MediaId(1)),
        Status::Ready {
            streams: 1,
            unsupported: 1
        }
    );
    assert!(manager.proxy(MediaId(1), 9).is_none());
    assert!(manager.proxy(MediaId(1), 0).is_some());
    fixture.close(manager);
}

#[test]
fn exact_path_aliases_share_enablement_removal_and_descriptor_identity() {
    let mut fixture = Fixture::new();
    let mut alias = fixture.project.media[0].clone();
    alias.id = MediaId(2);
    fixture.project.media.push(alias);
    fixture.library.reset_for(&fixture.project);
    fixture.settle_library();
    let mut manager = Manager::default();
    fixture.generate(&mut manager, 1);
    let first = manager.proxy(MediaId(1), 0).unwrap();
    assert_eq!(manager.proxy(MediaId(2), 0), Some(first.clone()));
    assert!(manager.set_enabled(MediaId(2), false));
    assert!(!manager.enabled(MediaId(1)) && !manager.enabled(MediaId(2)));
    assert!(manager.set_enabled(MediaId(1), true));
    assert_eq!(manager.proxy(MediaId(2), 0), Some(first.clone()));
    for _ in 0..3 {
        manager.poll(1, &fixture.library, &fixture.project);
    }
    assert_eq!(manager.proxy(MediaId(1), 0), Some(first.clone()));
    // An explicit second generation creates one new identity shared by aliases,
    // even when the native cache supplies the same already encoded bundle.
    let request = fixture.library.proxy_request(1, MediaId(2)).unwrap();
    manager
        .start(
            fixture.library.proxy_cache(),
            request.clone(),
            Arc::new(|| {}),
        )
        .unwrap();
    fixture.finish(&mut manager, 1);
    let newer = manager.proxy(MediaId(2), 0).unwrap();
    assert_ne!(newer, first);
    assert_eq!(manager.proxy(MediaId(1), 0), Some(newer.clone()));
    manager
        .remove(fixture.library.proxy_cache(), request, Arc::new(|| {}))
        .unwrap();
    assert!(!manager.enabled(MediaId(1)) && !manager.enabled(MediaId(2)));
    assert_eq!(manager.ready_streams(MediaId(1)), 0);
    assert_eq!(manager.ready_streams(MediaId(2)), 0);
    fixture.finish(&mut manager, 1);
    drop((first, newer));
    // Force the scheduled maintenance due now without waiting a wall-clock second.
    if let Some((_, due, _)) = &mut manager.cleanup {
        *due = Instant::now();
    }
    manager.poll(1, &fixture.library, &fixture.project);
    fixture.finish(&mut manager, 1);
    assert!(!manager.needs_maintenance());
    fixture.close(manager);
}

#[test]
fn completed_cleanup_busy_retries_after_another_instance_releases_budget_lock() {
    let mut fixture = Fixture::new();
    let mut manager = Manager::default();
    fixture.generate(&mut manager, 1);
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(fixture.directory.path().join("cache/.ct-budget-v1"))
        .unwrap();
    lock.try_lock().unwrap();
    manager.cleanup = Some((
        fixture.library.proxy_cache(),
        Instant::now(),
        Arc::new(|| {}),
    ));
    manager.poll(1, &fixture.library, &fixture.project);
    fixture.finish(&mut manager, 1);
    let retry_pending = manager.cleanup.is_some() && manager.needs_maintenance();
    drop(lock);
    // Release the independent lock before any assertion, including mutation failures.
    assert!(
        retry_pending,
        "a completed Busy prune must retain maintenance ownership"
    );
    if let Some((_, due, _)) = &mut manager.cleanup {
        *due = Instant::now();
    }
    manager.poll(1, &fixture.library, &fixture.project);
    fixture.finish(&mut manager, 1);
    assert!(!manager.needs_maintenance());
    fixture.close(manager);
}

#[test]
fn cache_configuration_change_renews_prepared_refresh_once_for_all_exact_path_aliases() {
    let mut fixture = Fixture::new();
    let mut alias = fixture.project.media[0].clone();
    alias.id = MediaId(2);
    fixture.project.media.push(alias);
    fixture.library.reset_for(&fixture.project);
    fixture.settle_library();
    fixture
        .library
        .reload_path(&fixture.project, &fixture.project.media[0].path);
    fixture.settle_library();
    assert!(fixture.request(1).refresh.is_some());
    let before = fixture.project.clone();
    let mut manager = Manager::default();
    fixture.generate(&mut manager, 1);
    let first = manager.proxy(MediaId(1), 0).unwrap();
    fixture
        .library
        .configure_cache(Some(crate::media_cache::CacheConfig {
            directory: fixture.directory.path().join("cache"),
            max_bytes: 4 * 1024 * 1024,
        }));
    manager.poll(1, &fixture.library, &fixture.project);
    assert_eq!(
        manager.proxy(MediaId(1), 0),
        Some(first.clone()),
        "identical configuration is a true no-op"
    );
    let new_directory = fixture.directory.path().join("replacement-cache");
    fixture
        .library
        .configure_cache(Some(crate::media_cache::CacheConfig {
            directory: new_directory.clone(),
            max_bytes: 4 * 1024 * 1024,
        }));
    manager.poll(1, &fixture.library, &fixture.project);
    assert_eq!(manager.ready_streams(MediaId(1)), 0);
    fixture.generate(&mut manager, 1);
    let second = manager.proxy(MediaId(1), 0).unwrap();
    assert_ne!(
        first, second,
        "changed cache generation has a fresh descriptor identity"
    );
    assert_eq!(manager.proxy(MediaId(2), 0), Some(second.clone()));
    assert!(
        std::fs::read_dir(new_directory.join("proxies-v1"))
            .unwrap()
            .flatten()
            .any(|entry| entry.path().join("manifest.json").is_file()),
        "actual bundle is published in the new cache"
    );
    let request_a = fixture.library.proxy_request(1, MediaId(1)).unwrap();
    let request_b = fixture.library.proxy_request(1, MediaId(2)).unwrap();
    let cache = fixture.library.proxy_cache();
    cache
        .waveform_with_ticket(&request_a.path, 99, 100, request_a.refresh.as_ref(), || {
            Ok(ct_media::Waveform {
                buckets_per_second: 100,
                peaks: vec![9; 100],
            })
        })
        .unwrap();
    let reused = cache
        .waveform_with_ticket(&request_b.path, 99, 100, request_b.refresh.as_ref(), || {
            panic!("aliases must share the same new prepared refresh revision")
        })
        .unwrap();
    assert_eq!(reused.peaks, vec![9; 100]);
    assert_eq!(fixture.project, before);
    drop((first, second));
    fixture.close(manager);
}
mod batch_commands;
mod batch_stop_cleanup;

use crate::test_failure_artifacts as failure_artifacts;
