//! Opt-in automatic candidates share the explicit owner, epoch and cancellation,
//! and yield to explicit work and capture without recording an outcome.
use super::*;
use crate::media_cache::CacheConfig;
use ct_model::{AudioStreamInfo, VideoStreamInfo};
use std::sync::atomic::AtomicUsize;

const DOCUMENT: u64 = 31;
const WAIT: Duration = Duration::from_secs(10);

fn stream(width: u32, height: u32, rate: Option<FrameRate>, codec: &str) -> VideoStreamInfo {
    VideoStreamInfo {
        index: 0,
        width,
        height,
        frame_rate: rate,
        codec: codec.into(),
        pixel_format: "yuv420p".into(),
        rotation: 0,
        bit_rate: None,
        title: None,
    }
}

fn info(video: Vec<VideoStreamInfo>) -> MediaInfo {
    MediaInfo {
        duration: Time::from_seconds(2.0),
        container: "matroska,webm".into(),
        video,
        audio: Vec::new(),
        file_size: 1,
        is_still_image: false,
    }
}

#[test]
fn heavy_video_is_decided_from_probe_metadata_only() {
    let heavy = |width, height, rate, codec| {
        is_heavy_video(&info(vec![stream(width, height, rate, codec)]))
    };
    let fps30 = Some(FrameRate::FPS_30);
    // More pixels than Full HD is heavy at any rate, also without a declared rate.
    assert!(heavy(3840, 2160, fps30, "h264"));
    assert!(heavy(2560, 1440, None, "h264"));
    assert!(heavy(1920, 1200, fps30, "vp9"));
    // Full HD and smaller in a cheap codec is light, including portrait phones.
    assert!(!heavy(1920, 1080, fps30, "h264"));
    assert!(!heavy(1080, 1920, fps30, "h264"));
    assert!(!heavy(1280, 720, Some(FrameRate::FPS_120), "h264"));
    // A rate above 60 fps counts from Full HD on; 59.94 and 60 are not above.
    assert!(heavy(1920, 1080, Some(FrameRate::FPS_120), "h264"));
    assert!(heavy(
        1080,
        1920,
        Some(FrameRate::new(120_000, 1001)),
        "h264"
    ));
    assert!(!heavy(1920, 1080, Some(FrameRate::FPS_60), "h264"));
    assert!(!heavy(1920, 1080, Some(FrameRate::FPS_59_94), "h264"));
    // A malformed (zero-denominator) rate never counts as high.
    assert!(!heavy(
        1920,
        1080,
        Some(FrameRate { num: 61, den: 0 }),
        "h264"
    ));
    // Expensive codecs are heavy at every size.
    for codec in EXPENSIVE_CODECS {
        assert!(heavy(640, 360, fps30, codec), "{codec}");
    }
    // Any heavy video stream counts (a recording's camera, for example).
    let mut two = info(vec![
        stream(1280, 720, fps30, "h264"),
        stream(3840, 2160, fps30, "h264"),
    ]);
    two.video[1].index = 1;
    assert!(is_heavy_video(&two));
    // Stills and audio-only media are never heavy.
    let mut still = info(vec![stream(8000, 6000, None, "mjpeg")]);
    still.is_still_image = true;
    assert!(!is_heavy_video(&still));
    let mut audio = info(Vec::new());
    audio.audio.push(AudioStreamInfo {
        index: 0,
        sample_rate: 48_000,
        channels: 2,
        codec: "aac".into(),
        bit_rate: None,
        title: None,
    });
    assert!(!is_heavy_video(&audio));
}

/// Counts actual workers through the existing seam; `held` keeps one waiting.
struct Gate {
    count: Arc<AtomicUsize>,
    entered: crossbeam_channel::Receiver<usize>,
    release: crossbeam_channel::Sender<()>,
}

fn gate(manager: &mut Manager, held: Option<usize>) -> Gate {
    let count = Arc::new(AtomicUsize::new(0));
    let counted = count.clone();
    let (entered, observed) = crossbeam_channel::unbounded();
    let (release, resume) = crossbeam_channel::bounded(1);
    manager.before_work = Some(Arc::new(move || {
        let ordinal = counted.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = entered.send(ordinal);
        if Some(ordinal) == held {
            resume
                .recv_timeout(WAIT)
                .expect("release the held automatic proxy worker");
        }
    }));
    Gate {
        count,
        entered: observed,
        release,
    }
}

impl Gate {
    fn launched(&self) -> usize {
        self.count.load(Ordering::SeqCst)
    }
}

fn add_source(fixture: &mut Fixture, id: MediaId) {
    let mut item = fixture.project.media[0].clone();
    item.id = id;
    item.path = fixture
        .directory
        .path()
        .join(format!("automatic-{}.mkv", id.0));
    item.name = format!("Automatic source {}", id.0);
    std::fs::copy(&fixture.project.media[0].path, &item.path).unwrap();
    fixture.project.media.push(item);
    fixture.library.sync(&fixture.project);
    fixture.settle_library();
}

fn queue(manager: &mut Manager, fixture: &Fixture, document: u64, id: u64) -> bool {
    manager.queue_automatic(document, &fixture.library, &fixture.project, MediaId(id))
}

/// One UI frame: poll, then automatic dispatch, like `sync_preview_proxies`.
fn frame(manager: &mut Manager, fixture: &mut Fixture, document: u64) {
    fixture.library.poll(&fixture.ctx);
    manager.poll(document, &fixture.library, &fixture.project);
    manager.dispatch_automatic(
        document,
        &fixture.library,
        &fixture.project,
        Arc::new(|| {}),
    );
}

fn drive(manager: &mut Manager, fixture: &mut Fixture, document: u64) {
    drive_in_order(manager, fixture, document);
}

/// Like [`drive`], returning the media of every job in launch order, the one
/// already running included. A job is only joined by the next poll, so each
/// launched job is still in the slot after the frame that started it.
fn drive_in_order(manager: &mut Manager, fixture: &mut Fixture, document: u64) -> Vec<u64> {
    let until = Instant::now() + WAIT;
    let mut order = Vec::new();
    let mut seen: Option<Arc<AtomicBool>> = None;
    let mut observe = |manager: &Manager| {
        if let Some(job) = &manager.job
            && seen
                .as_ref()
                .is_none_or(|seen| !Arc::ptr_eq(seen, &job.cancel))
        {
            seen = Some(job.cancel.clone());
            if let Some(request) = &job.request {
                order.push(request.media.0);
            }
        }
    };
    observe(manager);
    loop {
        frame(manager, fixture, document);
        observe(manager);
        if !manager.busy() && manager.automatic_waiting() == 0 {
            break;
        }
        assert!(
            Instant::now() < until,
            "automatic proxy work did not settle"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    order
}

/// Two waiting candidates (1 and 2) with the first one running and held, plus
/// a light source 3 for explicit work.
fn running_automatic() -> (Fixture, Manager, Gate) {
    let mut fixture = Fixture::new();
    add_source(&mut fixture, MediaId(2));
    add_source(&mut fixture, MediaId(3));
    let mut manager = Manager::default();
    let gate = gate(&mut manager, Some(1));
    assert!(queue(&mut manager, &fixture, DOCUMENT, 1));
    assert!(queue(&mut manager, &fixture, DOCUMENT, 2));
    frame(&mut manager, &mut fixture, DOCUMENT);
    (fixture, manager, gate)
}

fn request(fixture: &Fixture, id: u64) -> Request {
    fixture
        .library
        .proxy_request(DOCUMENT, MediaId(id))
        .unwrap()
}

#[test]
fn automatic_candidate_generates_the_default_profile_once() {
    let mut fixture = Fixture::new();
    let mut alias = fixture.project.media[0].clone();
    alias.id = MediaId(2);
    fixture.project.media.push(alias);
    fixture.library.reset_for(&fixture.project);
    fixture.settle_library();
    let before = fixture.project.clone();
    let mut manager = Manager::default();
    let gate = gate(&mut manager, None);
    assert!(queue(&mut manager, &fixture, DOCUMENT, 1));
    assert!(!queue(&mut manager, &fixture, DOCUMENT, 1), "one per media");
    assert!(
        !queue(&mut manager, &fixture, DOCUMENT, 2),
        "one per exact-path source"
    );
    assert_eq!(manager.automatic_waiting(), 1);
    // A waiting candidate never blocks explicit commands, yet keeps frames coming.
    assert!(!manager.busy());
    assert!(manager.needs_maintenance());
    assert_eq!(manager.status(MediaId(1)), Status::Idle);
    drive(&mut manager, &mut fixture, DOCUMENT);
    let launched = gate.launched();
    assert_eq!(launched, 1);
    assert!(
        matches!(manager.status(MediaId(1)), Status::Ready { streams: 1, .. }),
        "{:?}",
        manager.status(MediaId(1))
    );
    assert_eq!(manager.profile(MediaId(1)), Some(Profile::default()));
    assert!(manager.enabled(MediaId(1)));
    assert!(manager.proxy(MediaId(2), 0).is_some(), "aliases share it");
    // A ready proxy, also of an alias, is never prepared automatically again.
    assert!(!queue(&mut manager, &fixture, DOCUMENT, 1));
    assert!(!queue(&mut manager, &fixture, DOCUMENT, 2));
    drive(&mut manager, &mut fixture, DOCUMENT);
    assert_eq!(gate.launched(), 1);
    assert!(!manager.needs_maintenance());
    // Runtime-only: the project is unchanged.
    assert_eq!(fixture.project, before);
    manager.before_work = None;
    drop(gate);
    fixture.close(manager);
}

#[test]
fn automatic_candidates_wait_behind_explicit_work_and_need_an_enabled_cache() {
    let mut fixture = Fixture::new();
    add_source(&mut fixture, MediaId(2));
    let mut manager = Manager::default();
    let gate = gate(&mut manager, Some(1));
    // Explicit Generate owns the single native slot first.
    manager
        .start(
            fixture.library.proxy_cache(),
            fixture.library.proxy_request(DOCUMENT, MediaId(2)).unwrap(),
            Arc::new(|| {}),
        )
        .unwrap();
    let explicit_entered = gate.entered.recv_timeout(WAIT) == Ok(1);
    let queued = queue(&mut manager, &fixture, DOCUMENT, 1);
    let refused_running = !queue(&mut manager, &fixture, DOCUMENT, 2);
    for _ in 0..3 {
        frame(&mut manager, &mut fixture, DOCUMENT);
    }
    let waited = gate.launched() == 1 && manager.automatic_waiting() == 1;
    gate.release.send(()).unwrap();
    drive(&mut manager, &mut fixture, DOCUMENT);
    assert!(explicit_entered && queued && refused_running && waited);
    assert_eq!(gate.launched(), 2);
    assert!(matches!(manager.status(MediaId(1)), Status::Ready { .. }));
    assert!(matches!(manager.status(MediaId(2)), Status::Ready { .. }));

    // A cache configuration change expires waiting candidates; a disabled cache
    // refuses them, like explicit Generate.
    add_source(&mut fixture, MediaId(3));
    assert!(queue(&mut manager, &fixture, DOCUMENT, 3));
    fixture.library.configure_cache(Some(CacheConfig {
        directory: fixture.directory.path().join("other-cache"),
        max_bytes: 4 * 1024 * 1024,
    }));
    manager.poll(DOCUMENT, &fixture.library, &fixture.project);
    assert_eq!(manager.automatic_waiting(), 0);
    fixture.library.configure_cache(None);
    assert!(!queue(&mut manager, &fixture, DOCUMENT, 3));
    drive(&mut manager, &mut fixture, DOCUMENT);
    assert_eq!(gate.launched(), 2);
    manager.before_work = None;
    drop(gate);
    fixture.close(manager);
}

#[test]
fn removal_cancels_running_and_waiting_automatic_work() {
    let mut fixture = Fixture::new();
    add_source(&mut fixture, MediaId(2));
    add_source(&mut fixture, MediaId(3));
    let mut manager = Manager::default();
    let gate = gate(&mut manager, Some(1));
    for id in 1..=3 {
        assert!(queue(&mut manager, &fixture, DOCUMENT, id));
    }
    frame(&mut manager, &mut fixture, DOCUMENT);
    let held = gate.entered.recv_timeout(WAIT) == Ok(1);
    let running = matches!(manager.status(MediaId(1)), Status::Running { .. });
    let waiting = manager.automatic_waiting();
    // The user removes the running source and one waiting source from the bin.
    fixture
        .project
        .media
        .retain(|item| item.id != MediaId(1) && item.id != MediaId(2));
    manager.poll(DOCUMENT, &fixture.library, &fixture.project);
    let cancelling = manager.status(MediaId(1)) == Status::Cancelling;
    let remaining = manager.automatic_waiting();
    // Release and join precede assertions, even when an owner control regresses.
    gate.release.send(()).unwrap();
    drive(&mut manager, &mut fixture, DOCUMENT);
    assert!(held && running && cancelling);
    assert_eq!((waiting, remaining), (2, 1));
    assert_eq!(
        gate.launched(),
        2,
        "only the kept source started afterwards"
    );
    for id in [1, 2] {
        assert_eq!(manager.status(MediaId(id)), Status::Idle);
        assert_eq!(manager.ready_streams(MediaId(id)), 0);
    }
    assert!(matches!(manager.status(MediaId(3)), Status::Ready { .. }));
    manager.before_work = None;
    drop(gate);
    fixture.close(manager);
}

#[test]
fn document_replacement_and_cancel_discard_automatic_work() {
    let mut fixture = Fixture::new();
    add_source(&mut fixture, MediaId(2));
    let mut manager = Manager::default();
    let first = gate(&mut manager, Some(1));
    assert!(queue(&mut manager, &fixture, DOCUMENT, 1));
    assert!(queue(&mut manager, &fixture, DOCUMENT, 2));
    frame(&mut manager, &mut fixture, DOCUMENT);
    let held = first.entered.recv_timeout(WAIT) == Ok(1);
    // Closing or replacing the document changes its instance identity.
    manager.poll(DOCUMENT + 1, &fixture.library, &fixture.project);
    let cancelling = manager.status(MediaId(1)) == Status::Cancelling;
    let dropped = manager.automatic_waiting() == 0;
    first.release.send(()).unwrap();
    drive(&mut manager, &mut fixture, DOCUMENT + 1);
    assert!(held && cancelling && dropped);
    assert_eq!(first.launched(), 1);
    assert_eq!(manager.status(MediaId(1)), Status::Idle);
    assert_eq!(manager.ready_streams(MediaId(2)), 0);

    // Switching the preference off discards waiting candidates only.
    assert!(queue(&mut manager, &fixture, DOCUMENT + 2, 2));
    manager.discard_automatic();
    assert_eq!(manager.automatic_waiting(), 0);
    drive(&mut manager, &mut fixture, DOCUMENT + 2);
    assert_eq!(first.launched(), 1);

    // Cancel stops the running automatic job and discards the waiting one.
    let second = gate(&mut manager, Some(1));
    let document = DOCUMENT + 4;
    assert!(queue(&mut manager, &fixture, document, 1));
    assert!(queue(&mut manager, &fixture, document, 2));
    frame(&mut manager, &mut fixture, document);
    let held = second.entered.recv_timeout(WAIT) == Ok(1);
    manager.cancel();
    let cancelling = manager.status(MediaId(1)) == Status::Cancelling;
    let discarded = manager.automatic_waiting() == 0;
    second.release.send(()).unwrap();
    drive(&mut manager, &mut fixture, document);
    assert!(held && cancelling && discarded);
    assert_eq!(second.launched(), 1);
    assert_eq!(manager.status(MediaId(1)), Status::Cancelled);
    assert_eq!(manager.status(MediaId(2)), Status::Idle);
    // The cancelled outcome is the user's decision; it is not retried.
    assert!(!queue(&mut manager, &fixture, document, 1));
    // Importing the same file again (an exact-path alias) respects it too.
    let mut again = fixture.project.media[0].clone();
    again.id = MediaId(7);
    fixture.project.media.push(again);
    fixture.library.sync(&fixture.project);
    fixture.settle_library();
    manager.poll(document, &fixture.library, &fixture.project);
    assert_eq!(manager.status(MediaId(1)), Status::Cancelled);
    assert!(
        !queue(&mut manager, &fixture, document, 7),
        "an alias shares the Cancelled decision"
    );
    drive(&mut manager, &mut fixture, document);
    assert_eq!(second.launched(), 1);
    manager.before_work = None;
    drop((first, second));
    fixture.close(manager);
}

#[test]
fn explicit_generate_preempts_automatic_work_which_continues_afterwards() {
    let (mut fixture, mut manager, gate) = running_automatic();
    let held = gate.entered.recv_timeout(WAIT) == Ok(1);
    let running = matches!(manager.status(MediaId(1)), Status::Running { .. });
    // Automatic work occupies the slot but refuses no explicit admission.
    let admissible = manager.busy() && !manager.explicit_busy();
    let started = manager.start_with_profile(
        fixture.library.proxy_cache(),
        request(&fixture, 3),
        Profile::P360,
        Arc::new(|| {}),
    );
    // Accepted at once; it starts when the preempted worker has retired.
    let deferred = manager.explicit_busy()
        && manager.status(MediaId(3))
            == Status::Running {
                stream: 0,
                frames: 0,
                source_time: Time::ZERO,
            }
        && manager.status(MediaId(1)) == Status::Idle;
    let refused = manager.start(
        fixture.library.proxy_cache(),
        request(&fixture, 2),
        Arc::new(|| {}),
    ) == Err(Failure::Busy);
    gate.release.send(()).unwrap();
    let order = drive_in_order(&mut manager, &mut fixture, DOCUMENT);
    assert!(held && running && admissible && deferred && refused);
    assert_eq!(started, Ok(()));
    assert_eq!(
        order,
        [1, 3, 1, 2],
        "explicit work first, then the preempted candidate, then the rest"
    );
    assert_eq!(gate.launched(), 4);
    assert_eq!(manager.profile(MediaId(3)), Some(Profile::P360));
    for id in [1, 2] {
        assert!(
            matches!(manager.status(MediaId(id)), Status::Ready { .. }),
            "preemption recorded no outcome: {:?}",
            manager.status(MediaId(id))
        );
        assert_eq!(manager.profile(MediaId(id)), Some(Profile::default()));
    }
    manager.before_work = None;
    drop(gate);
    fixture.close(manager);
}

#[test]
fn explicit_batch_preempts_automatic_work_which_continues_afterwards() {
    let (mut fixture, mut manager, gate) = running_automatic();
    let held = gate.entered.recv_timeout(WAIT) == Ok(1);
    let started = manager.start_batch(
        fixture.library.proxy_cache(),
        vec![request(&fixture, 3)],
        Profile::P360,
        Arc::new(|| {}),
    );
    let preempted = manager.explicit_busy()
        && manager.batch_active()
        && manager.status(MediaId(1)) == Status::Idle;
    gate.release.send(()).unwrap();
    let order = drive_in_order(&mut manager, &mut fixture, DOCUMENT);
    assert!(held && preempted);
    assert_eq!(started, Ok(()));
    assert_eq!(order, [1, 3, 1, 2]);
    assert_eq!(
        manager.batch_report().unwrap().rows[0].phase,
        BatchPhase::Ready {
            streams: 1,
            unsupported: 0
        }
    );
    for id in [1, 2] {
        assert!(matches!(manager.status(MediaId(id)), Status::Ready { .. }));
    }
    manager.before_work = None;
    drop(gate);
    fixture.close(manager);
}

#[test]
fn explicit_work_for_the_automatic_source_replaces_its_candidate() {
    let mut fixture = Fixture::new();
    let mut manager = Manager::default();
    let gate = gate(&mut manager, Some(1));
    assert!(queue(&mut manager, &fixture, DOCUMENT, 1));
    frame(&mut manager, &mut fixture, DOCUMENT);
    let held = gate.entered.recv_timeout(WAIT) == Ok(1);
    let started = manager.start_with_profile(
        fixture.library.proxy_cache(),
        request(&fixture, 1),
        Profile::P1080,
        Arc::new(|| {}),
    );
    let deferred = matches!(manager.status(MediaId(1)), Status::Running { .. });
    gate.release.send(()).unwrap();
    let order = drive_in_order(&mut manager, &mut fixture, DOCUMENT);
    assert!(held && deferred);
    assert_eq!(started, Ok(()));
    assert_eq!(
        order,
        [1, 1],
        "the candidate never runs after explicit work"
    );
    assert_eq!(gate.launched(), 2);
    assert_eq!(manager.profile(MediaId(1)), Some(Profile::P1080));
    manager.before_work = None;
    drop(gate);
    fixture.close(manager);
}

#[test]
fn cancelling_deferred_explicit_work_keeps_automatic_candidates() {
    let (mut fixture, mut manager, gate) = running_automatic();
    let held = gate.entered.recv_timeout(WAIT) == Ok(1);
    let started = manager.start(
        fixture.library.proxy_cache(),
        request(&fixture, 3),
        Arc::new(|| {}),
    );
    manager.cancel();
    let cancelled = manager.status(MediaId(3)) == Status::Cancelled
        && !manager.explicit_busy()
        && manager.automatic_waiting() == 1;
    gate.release.send(()).unwrap();
    let order = drive_in_order(&mut manager, &mut fixture, DOCUMENT);
    assert!(held && cancelled);
    assert_eq!(started, Ok(()));
    assert_eq!(order, [1, 1, 2], "only the explicit work was cancelled");
    assert_eq!(manager.status(MediaId(3)), Status::Cancelled);
    for id in [1, 2] {
        assert!(matches!(manager.status(MediaId(id)), Status::Ready { .. }));
    }
    manager.before_work = None;
    drop(gate);
    fixture.close(manager);
}

#[test]
fn capture_preemption_requeues_without_an_outcome_but_respects_cancel() {
    let (mut fixture, mut manager, first) = running_automatic();
    let held = first.entered.recv_timeout(WAIT) == Ok(1);
    // A capture starts: the app preempts and stops dispatching automatic work.
    let preempted = manager.preempt_automatic();
    let once = !manager.preempt_automatic();
    let idle = manager.status(MediaId(1)) == Status::Idle && !manager.explicit_busy();
    first.release.send(()).unwrap();
    let until = Instant::now() + WAIT;
    while manager.busy() {
        fixture.library.poll(&fixture.ctx);
        manager.poll(DOCUMENT, &fixture.library, &fixture.project);
        assert!(Instant::now() < until, "preempted worker did not retire");
        std::thread::sleep(Duration::from_millis(2));
    }
    let requeued = manager.automatic_waiting() == 2
        && manager.status(MediaId(1)) == Status::Idle
        && manager.ready_streams(MediaId(1)) == 0;
    // The capture ended: both candidates continue, the preempted one first.
    let order = drive_in_order(&mut manager, &mut fixture, DOCUMENT);
    assert!(held && preempted && once && idle && requeued);
    assert_eq!(order, [1, 2]);
    assert_eq!(first.launched(), 3);

    // A job the user cancelled keeps that decision; preemption leaves it alone.
    let second = gate(&mut manager, Some(1));
    assert!(queue(&mut manager, &fixture, DOCUMENT, 3));
    frame(&mut manager, &mut fixture, DOCUMENT);
    let held = second.entered.recv_timeout(WAIT) == Ok(1);
    manager.cancel();
    let refused = !manager.preempt_automatic();
    second.release.send(()).unwrap();
    drive(&mut manager, &mut fixture, DOCUMENT);
    assert!(held && refused);
    assert_eq!(manager.status(MediaId(3)), Status::Cancelled);
    assert!(!queue(&mut manager, &fixture, DOCUMENT, 3));
    manager.before_work = None;
    drop((first, second));
    fixture.close(manager);
}

/// The cache reports a cancel that lands between its stages (reserve, cache-hit
/// check, publish) as Stale, not Cancelled. A preemption there is still no outcome:
/// the candidate waits again and later completes.
#[test]
fn preemption_at_a_cache_stage_requeues_without_a_stale_outcome() {
    use crate::media_cache::{observation::Event, transaction::Stage};
    for stage in [Stage::Reserve, Stage::Publish] {
        let mut fixture = Fixture::new();
        let mut manager = Manager::default();
        let cache = fixture.library.proxy_cache();
        let (entered, reached) = crossbeam_channel::bounded(1);
        let (release, resume) = crossbeam_channel::bounded::<()>(1);
        cache.set_observer(Arc::new(move |event| {
            if event == Event::Acquired(stage) {
                let _ = entered.try_send(());
                let _ = resume.recv_timeout(WAIT);
            }
        }));
        assert!(queue(&mut manager, &fixture, DOCUMENT, 1));
        frame(&mut manager, &mut fixture, DOCUMENT);
        let held = reached.recv_timeout(WAIT).is_ok();
        let preempted = manager.preempt_automatic();
        release.send(()).unwrap();
        let until = Instant::now() + WAIT;
        while manager.busy() {
            fixture.library.poll(&fixture.ctx);
            manager.poll(DOCUMENT, &fixture.library, &fixture.project);
            assert!(Instant::now() < until, "preempted worker did not retire");
            std::thread::sleep(Duration::from_millis(2));
        }
        cache.set_observer(Arc::new(|_| {}));
        let status = manager.status(MediaId(1));
        let waiting = manager.automatic_waiting();
        assert!(held && preempted, "{stage:?}");
        assert_eq!(status, Status::Idle, "{stage:?}: no outcome");
        assert_eq!(waiting, 1, "{stage:?}: the candidate waits again");
        drive(&mut manager, &mut fixture, DOCUMENT);
        assert!(
            matches!(manager.status(MediaId(1)), Status::Ready { .. }),
            "{stage:?}: the candidate completes afterwards"
        );
        fixture.close(manager);
    }
}
