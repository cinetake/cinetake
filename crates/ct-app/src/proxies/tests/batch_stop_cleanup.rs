//! Actual budget/configuration and worker ownership establish batch stopping rules.
use super::*;
use crate::media_cache::{CacheConfig, observation::Event, transaction::Stage};
use crate::proxies::BatchPhase;
use std::sync::atomic::AtomicUsize;

const DOCUMENT: u64 = 23;
const WAIT: Duration = Duration::from_secs(10);

struct OwnedFixture(Option<Fixture>);

impl OwnedFixture {
    fn new() -> Self {
        let mut fixture = Fixture::new();
        let source = fixture.project.media[0].clone();
        for id in [2, 3] {
            let mut item = source.clone();
            item.id = MediaId(id);
            item.path = fixture.directory.path().join(format!("source-{id}.mkv"));
            item.name = format!("Generated source {id}");
            std::fs::copy(&source.path, &item.path).unwrap();
            fixture.project.media.push(item);
        }
        fixture.library.sync(&fixture.project);
        fixture.settle_library();
        std::fs::write(
            fixture.directory.path().join("original-project.json"),
            fixture.project.to_json(None).unwrap(),
        )
        .unwrap();
        Self(Some(fixture))
    }

    fn get(&mut self) -> &mut Fixture {
        self.0.as_mut().unwrap()
    }

    fn close(mut self) {
        self.0.take().unwrap().close(Manager::default());
    }
}

impl Drop for OwnedFixture {
    fn drop(&mut self) {
        if let Some(Fixture {
            directory, library, ..
        }) = self.0.take()
        {
            drop(library);
            drop(failure_artifacts::FailureArtifacts::from_directory(
                directory,
            ));
        }
    }
}

struct Snapshot {
    project: Project,
    json: String,
    bytes: Vec<(PathBuf, Vec<u8>)>,
    generations: Vec<(MediaId, u64)>,
}

impl Snapshot {
    fn new(fixture: &Fixture) -> Self {
        Self {
            project: fixture.project.clone(),
            json: fixture.project.to_json(None).unwrap(),
            bytes: fixture
                .project
                .media
                .iter()
                .map(|item| (item.path.clone(), std::fs::read(&item.path).unwrap()))
                .collect(),
            generations: fixture
                .project
                .media
                .iter()
                .map(|item| (item.id, fixture.library.get(item.id).unwrap().generation()))
                .collect(),
        }
    }

    fn unchanged(&self, fixture: &Fixture) {
        assert_eq!(fixture.project, self.project);
        assert_eq!(fixture.project.to_json(None).unwrap(), self.json);
        for (path, bytes) in &self.bytes {
            assert_eq!(&std::fs::read(path).unwrap(), bytes);
        }
        for (id, generation) in &self.generations {
            assert_eq!(fixture.library.get(*id).unwrap().generation(), *generation);
        }
    }
}

fn requests(fixture: &Fixture, ids: &[u64]) -> Vec<Request> {
    ids.iter()
        .map(|id| {
            fixture
                .library
                .proxy_request(DOCUMENT, MediaId(*id))
                .unwrap()
        })
        .collect()
}

/// Only the chosen actual worker ordinal is held before native/cache work.
/// Record each owned thread's request after poll; None denotes actual cleanup.
struct OwnedManager {
    manager: Manager,
    entered: crossbeam_channel::Receiver<usize>,
    release: crossbeam_channel::Sender<()>,
    count: Arc<AtomicUsize>,
    hold_ordinal: usize,
    owners: Vec<(std::thread::ThreadId, Option<MediaId>)>,
}

impl OwnedManager {
    fn new(mut manager: Manager, hold_ordinal: usize) -> Self {
        let (entered, observed) = crossbeam_channel::unbounded();
        let (release, resume) = crossbeam_channel::bounded(1);
        let count = Arc::new(AtomicUsize::new(0));
        let counted = count.clone();
        manager.before_work = Some(Arc::new(move || {
            let ordinal = counted.fetch_add(1, Ordering::SeqCst) + 1;
            let _ = entered.send(ordinal);
            if ordinal == hold_ordinal {
                resume
                    .recv_timeout(WAIT)
                    .expect("release the owned proxy worker");
            }
        }));
        Self {
            manager,
            entered: observed,
            release,
            count,
            hold_ordinal,
            owners: Vec::new(),
        }
    }

    fn start(&mut self, fixture: &Fixture, ids: &[u64]) -> Result<(), Failure> {
        self.manager.start_batch(
            fixture.library.proxy_cache(),
            requests(fixture, ids),
            Profile::P360,
            Arc::new(|| {}),
        )
    }

    fn poll(&mut self, fixture: &mut Fixture) {
        fixture.library.poll(&fixture.ctx);
        self.manager
            .poll(DOCUMENT, &fixture.library, &fixture.project);
        if let Some(job) = &self.manager.job {
            let thread = job.thread.thread().id();
            if !self.owners.iter().any(|(seen, _)| *seen == thread) {
                self.owners
                    .push((thread, job.request.as_ref().map(|r| r.media)));
            }
        }
    }

    fn until_held(&mut self, fixture: &mut Fixture) -> bool {
        let until = Instant::now() + WAIT;
        loop {
            self.poll(fixture);
            if self
                .entered
                .try_iter()
                .any(|ordinal| ordinal == self.hold_ordinal)
            {
                return true;
            }
            if Instant::now() >= until {
                return false;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn drain(&mut self, fixture: &mut Fixture) -> bool {
        let _ = self.release.try_send(());
        let until = Instant::now() + WAIT;
        loop {
            self.poll(fixture);
            if !self.manager.busy() {
                break;
            }
            assert!(Instant::now() < until, "owned batch/cleanup did not retire");
            std::thread::sleep(Duration::from_millis(2));
        }
        let mut retired = self.manager.job.is_none();
        for _ in 0..3 {
            if !retired {
                break;
            }
            self.poll(fixture);
            while self.manager.busy() {
                assert!(Instant::now() < until, "extra ordinary poll did not retire");
                std::thread::sleep(Duration::from_millis(2));
                self.poll(fixture);
            }
            retired &= self.manager.job.is_none();
        }
        if self.manager.job.is_some() {
            self.manager.cancel();
            if let Some(job) = self.manager.job.take() {
                let _ = job.thread.join();
            }
        }
        retired
    }

    fn entries(&self) -> usize {
        self.count.load(Ordering::SeqCst)
    }

    fn order(&self) -> Vec<Option<MediaId>> {
        self.owners.iter().map(|(_, id)| *id).collect()
    }
}

impl Drop for OwnedManager {
    fn drop(&mut self) {
        let _ = self.release.try_send(());
        self.manager.cancel();
        if let Some(job) = self.manager.job.take() {
            let _ = job.thread.join();
        }
    }
}

fn configured_cache(fixture: &mut Fixture, max_bytes: u64) -> (MediaCache, PathBuf) {
    let cache = fixture.library.proxy_cache();
    let epoch = cache.proxy_epoch().unwrap() + 1;
    let directory = fixture.directory.path().join("stop-cache");
    let (finished, done) = crossbeam_channel::bounded(1);
    cache.set_observer(Arc::new(move |event| {
        if event == Event::PruneFinished(epoch) {
            let _ = finished.try_send(());
        }
    }));
    fixture.library.configure_cache(Some(CacheConfig {
        directory: directory.clone(),
        max_bytes,
    }));
    done.recv_timeout(WAIT).unwrap();
    cache.set_observer(Arc::new(|_| {}));
    (cache, directory)
}

fn external_budget_lock(directory: &std::path::Path) -> std::fs::File {
    use std::io::Read;
    let mut file = std::fs::File::options()
        .read(true)
        .write(true)
        .open(directory.join(".ct-budget-v1"))
        .unwrap();
    let mut magic = [0; 8];
    file.read_exact(&mut magic).unwrap();
    assert_eq!(&magic, b"CTBUDG01");
    file.try_lock().unwrap();
    file
}

#[test]
fn actual_external_busy_and_tiny_budget_stop_the_batch_without_a_retry_or_prefix_advance() {
    for budget in [false, true] {
        let mut owned = OwnedFixture::new();
        let fixture = owned.get();
        // One byte cannot admit even the cache's eight-byte real budget owner.
        let (cache, directory) =
            configured_cache(fixture, if budget { 1 } else { 4 * 1024 * 1024 });
        let before = Snapshot::new(fixture);
        let epoch = cache.proxy_epoch();
        let acquired = Arc::new(AtomicUsize::new(0));
        let rejected = Arc::new(AtomicUsize::new(0));
        let observed_acquired = acquired.clone();
        let observed_rejected = rejected.clone();
        cache.set_observer(Arc::new(move |event| match event {
            Event::Acquired(Stage::Initial) => {
                observed_acquired.fetch_add(1, Ordering::SeqCst);
            }
            Event::Rejected(Stage::Initial, std::io::ErrorKind::WouldBlock) => {
                observed_rejected.fetch_add(1, Ordering::SeqCst);
            }
            _ => {}
        }));
        let mut worker = OwnedManager::new(Manager::default(), 1);
        worker.start(fixture, &[1, 2, 3]).unwrap();
        let held = worker.until_held(fixture);
        // Declared after the native owner: unwind releases this independent lock
        // before cancelling/joining any owned worker.
        let external = (!budget).then(|| external_budget_lock(&directory));
        let retired = worker.drain(fixture);
        let expected = if budget {
            Failure::Budget
        } else {
            Failure::Busy
        };
        let failed = worker.manager.status(MediaId(1));
        let stopped = worker.manager.batch_report().is_some_and(|report| {
            report.stop_reason.as_ref() == Some(&expected)
                && report.rows.len() == 3
                && matches!(&report.rows[0].phase, BatchPhase::Failed(error) if error == &expected)
                && report.rows[1..]
                    .iter()
                    .all(|row| matches!(row.phase, BatchPhase::NotStarted))
        });
        let inactive = !worker.manager.batch_active();
        let entries_before_release = worker.entries();
        drop(external);
        // Releasing a foreign owner does not authorize automatic resubmission.
        let remained_retired = worker.drain(fixture);
        cache.set_observer(Arc::new(|_| {}));

        assert!(held && retired && remained_retired && stopped && inactive);
        assert_eq!(failed, Status::Failed(expected));
        assert_eq!(entries_before_release, 1);
        assert_eq!(worker.entries(), 1);
        assert_eq!(worker.order(), vec![Some(MediaId(1))]);
        assert_eq!(acquired.load(Ordering::SeqCst), usize::from(budget));
        assert_eq!(rejected.load(Ordering::SeqCst), usize::from(!budget));
        for id in [1, 2, 3] {
            assert_eq!(worker.manager.ready_streams(MediaId(id)), 0);
        }
        assert_eq!(cache.proxy_epoch(), epoch);
        before.unchanged(fixture);
        drop(worker);
        owned.close();
    }
}

#[test]
fn cancel_after_first_success_retains_both_prior_ready_results_and_stops_the_third_source() {
    let mut owned = OwnedFixture::new();
    let fixture = owned.get();
    let before = Snapshot::new(fixture);
    let mut manager = Manager::default();
    manager
        .start(
            fixture.library.proxy_cache(),
            requests(fixture, &[2]).remove(0),
            Arc::new(|| {}),
        )
        .unwrap();
    fixture.finish(&mut manager, DOCUMENT);
    let old_second = manager.proxy(MediaId(2), 0).unwrap();
    let mut worker = OwnedManager::new(manager, 2);
    worker.start(fixture, &[1, 2, 3]).unwrap();
    let held = worker.until_held(fixture);
    let first = worker.manager.proxy(MediaId(1), 0);
    let second_during = worker.manager.proxy(MediaId(2), 0);
    let completed_before_cancel = worker.manager.batch_report().is_some_and(|report| {
        matches!(
            report.rows[0].phase,
            BatchPhase::Ready {
                streams: 1,
                unsupported: 0
            }
        ) && matches!(
            report.rows[1].phase,
            BatchPhase::Working { media: MediaId(2) }
        ) && matches!(report.rows[2].phase, BatchPhase::Waiting)
    });
    worker.manager.cancel();
    worker.manager.cancel();
    let held_cancel = worker.manager.busy()
        && worker.manager.batch_active()
        && worker
            .manager
            .job
            .as_ref()
            .is_some_and(|job| !job.thread.is_finished() && job.cancel.load(Ordering::Acquire));
    let immediate_pending = worker.manager.batch_report().is_some_and(|report| {
        report.stop_reason == Some(Failure::Cancelled)
            && matches!(
                report.rows[1].phase,
                BatchPhase::Working { media: MediaId(2) }
            )
            && matches!(report.rows[2].phase, BatchPhase::NotStarted)
    });
    let refused = worker.manager.remove(
        fixture.library.proxy_cache(),
        requests(fixture, &[1]).remove(0),
        Arc::new(|| {}),
    ) == Err(Failure::Busy);
    let retired = worker.drain(fixture);
    let final_report = worker.manager.batch_report().is_some_and(|report| {
        report.stop_reason == Some(Failure::Cancelled)
            && matches!(
                report.rows[0].phase,
                BatchPhase::Ready {
                    streams: 1,
                    unsupported: 0
                }
            )
            && matches!(report.rows[1].phase, BatchPhase::Failed(Failure::Cancelled))
            && matches!(report.rows[2].phase, BatchPhase::NotStarted)
    });

    assert!(
        held && completed_before_cancel
            && held_cancel
            && immediate_pending
            && refused
            && retired
            && final_report
    );
    assert_eq!(worker.entries(), 2);
    assert_eq!(worker.order(), vec![Some(MediaId(1)), Some(MediaId(2))]);
    assert!(first.is_some());
    assert_eq!(worker.manager.proxy(MediaId(1), 0), first);
    assert_eq!(second_during.as_ref(), Some(&old_second));
    assert_eq!(
        worker.manager.proxy(MediaId(2), 0).as_ref(),
        Some(&old_second)
    );
    assert_eq!(worker.manager.profile(MediaId(1)), Some(Profile::P360));
    assert_eq!(worker.manager.profile(MediaId(2)), Some(Profile::P720));
    assert_eq!(worker.manager.ready_streams(MediaId(3)), 0);
    assert!(!worker.manager.batch_active());
    before.unchanged(fixture);
    drop((worker, first, second_during, old_second));
    owned.close();
}

fn pending_cleanup(fixture: &mut Fixture) -> (Manager, PreviewProxy) {
    let mut manager = Manager::default();
    fixture.generate(&mut manager, DOCUMENT);
    let held_reader = manager.proxy(MediaId(1), 0).unwrap();
    manager
        .remove(
            fixture.library.proxy_cache(),
            fixture.request(DOCUMENT),
            Arc::new(|| {}),
        )
        .unwrap();
    fixture.finish(&mut manager, DOCUMENT);
    // Actual Remove retired the bundle; actual Prune cannot delete its held
    // reader yet and schedules an ordinary future cleanup retry.
    assert!(manager.job.is_none() && manager.cleanup.is_some());
    (manager, held_reader)
}

fn await_cleanup_due(manager: &Manager) {
    let due = manager.cleanup.as_ref().expect("actual pending cleanup").1;
    while Instant::now() < due {
        std::thread::sleep(
            Duration::from_millis(2).min(due.saturating_duration_since(Instant::now())),
        );
    }
}

#[test]
fn due_cleanup_waits_for_the_finite_fifo_then_resumes_without_becoming_a_report_row() {
    let mut owned = OwnedFixture::new();
    let fixture = owned.get();
    let before = Snapshot::new(fixture);
    let (manager, held_reader) = pending_cleanup(fixture);
    await_cleanup_due(&manager);
    let mut worker = OwnedManager::new(manager, 1);
    worker.start(fixture, &[2, 3]).unwrap();
    let held = worker.until_held(fixture);
    let first_owner = worker
        .manager
        .job
        .as_ref()
        .and_then(|job| job.request.as_ref())
        .map(|r| r.media);
    let pending_preserved = worker
        .manager
        .cleanup
        .as_ref()
        .is_some_and(|(_, due, _)| *due <= Instant::now());
    let retired = worker.drain(fixture);
    let order_before_reader_release = worker.order();
    let terminal_report = worker.manager.batch_report().is_some_and(|report| {
        report.selected_entries == 2
            && report.rows.len() == 2
            && report.stop_reason.is_none()
            && report.rows.iter().all(|row| {
                matches!(
                    row.phase,
                    BatchPhase::Ready {
                        streams: 1,
                        unsupported: 0
                    }
                )
            })
    });
    let still_pending = worker.manager.cleanup.is_some();
    drop(held_reader);
    await_cleanup_due(&worker.manager);
    let final_retired = worker.drain(fixture);

    assert!(
        held && pending_preserved && retired && terminal_report && still_pending && final_retired
    );
    assert_eq!(first_owner, Some(MediaId(2)));
    assert_eq!(
        order_before_reader_release,
        vec![Some(MediaId(2)), Some(MediaId(3)), None]
    );
    assert_eq!(
        worker.order(),
        vec![Some(MediaId(2)), Some(MediaId(3)), None, None]
    );
    assert_eq!(worker.entries(), 4);
    assert!(worker.manager.cleanup.is_none());
    assert!(!worker.manager.batch_active());
    for id in [2, 3] {
        assert_eq!(worker.manager.ready_streams(MediaId(id)), 1);
        assert_eq!(worker.manager.profile(MediaId(id)), Some(Profile::P360));
    }
    before.unchanged(fixture);
    drop(worker);
    owned.close();
}

#[test]
fn running_cleanup_refuses_batch_admission_without_losing_its_native_owner() {
    let mut owned = OwnedFixture::new();
    let fixture = owned.get();
    let before = Snapshot::new(fixture);
    let (manager, held_reader) = pending_cleanup(fixture);
    await_cleanup_due(&manager);
    let mut worker = OwnedManager::new(manager, 1);
    let held = worker.until_held(fixture);
    let prune_owner = worker.manager.job.as_ref().is_some_and(|job| {
        job.request.is_none() && !job.thread.is_finished() && !job.cancel.load(Ordering::Acquire)
    });
    let result = worker.start(fixture, &[2, 3]);
    let still_owned = worker.manager.busy()
        && worker.manager.job.as_ref().is_some_and(|job| {
            job.request.is_none()
                && !job.thread.is_finished()
                && !job.cancel.load(Ordering::Acquire)
        });
    let no_report = worker.manager.batch_report().is_none();
    let retired = worker.drain(fixture);
    let order_before_reader_release = worker.order();
    drop(held_reader);
    await_cleanup_due(&worker.manager);
    let final_retired = worker.drain(fixture);

    assert!(held && prune_owner && still_owned && no_report && retired && final_retired);
    assert_eq!(result, Err(Failure::Busy));
    assert_eq!(order_before_reader_release, vec![None]);
    assert_eq!(worker.order(), vec![None, None]);
    assert_eq!(worker.entries(), 2);
    assert!(worker.manager.batch_report().is_none());
    assert!(worker.manager.cleanup.is_none());
    for id in [2, 3] {
        assert_eq!(worker.manager.ready_streams(MediaId(id)), 0);
    }
    before.unchanged(fixture);
    drop(worker);
    owned.close();
}

#[test]
fn actual_worker_panic_stops_pending_sources_and_keeps_previous_ready_playable() {
    let mut owned = OwnedFixture::new();
    let fixture = owned.get();
    let before = Snapshot::new(fixture);
    let mut manager = Manager::default();
    fixture.generate(&mut manager, DOCUMENT);
    let previous = manager.proxy(MediaId(1), 0).unwrap();
    let mut worker = OwnedManager::new(manager, 0);
    let entered = worker.count.clone();
    worker.manager.before_work = Some(Arc::new(move || {
        if entered.fetch_add(1, Ordering::SeqCst) == 0 {
            panic!("intentional owned batch worker panic before media work");
        }
    }));
    worker.start(fixture, &[1, 2, 3]).unwrap();
    // This successful spawn really unwinds in its worker and is joined by poll.
    // It exercises JoinErr, not an operating-system thread-spawn failure.
    let retired = worker.drain(fixture);
    let report = worker.manager.batch_report().unwrap();
    let phases: Vec<_> = report.rows.iter().map(|row| row.phase.clone()).collect();
    let stop_reason = report.stop_reason.clone();
    let current = worker.manager.proxy(MediaId(1), 0);

    assert!(retired && worker.manager.job.is_none() && !worker.manager.batch_active());
    assert_eq!(
        worker.entries(),
        1,
        "panic must not retry or start a pending source"
    );
    assert_eq!(worker.order(), vec![Some(MediaId(1))]);
    assert_eq!(stop_reason, Some(Failure::WorkerFailed));
    assert_eq!(
        phases,
        vec![
            BatchPhase::Failed(Failure::WorkerFailed),
            BatchPhase::NotStarted,
            BatchPhase::NotStarted,
        ]
    );
    assert_eq!(
        worker.manager.status(MediaId(1)),
        Status::Failed(Failure::WorkerFailed)
    );
    assert_eq!(current.as_ref(), Some(&previous));
    assert_eq!(worker.manager.profile(MediaId(1)), Some(Profile::P720));
    assert!(worker.manager.enabled(MediaId(1)));
    assert_eq!(
        [1, 2, 3].map(|id| worker.manager.ready_streams(MediaId(id))),
        [1, 0, 0]
    );

    // Prove that the retained descriptor still produces an actual preview frame,
    // after the failed worker has retired, without a fallback to the original.
    let item = &fixture.project.media[0];
    let mut player = ct_engine::MediaPlayer::open(&item.path, &item.info, None, || {});
    player.set_preview_source(current.clone()).unwrap();
    let at = Time::from_millis(20);
    player.seek(at);
    let deadline = Instant::now() + WAIT;
    loop {
        assert!(player.update().is_empty());
        assert!(
            player.take_preview_event().is_none(),
            "retained proxy must not fall back"
        );
        if player
            .current_frame()
            .is_some_and(|(frame, _)| frame.pts == at)
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "retained proxy picture after worker panic"
        );
        std::thread::yield_now();
    }
    let mut original = ct_media::VideoDecoder::open(&item.path, Some(0)).unwrap();
    let expected = original.frame_at(at).unwrap().unwrap();
    let (frame, _) = player.current_frame().unwrap();
    assert_eq!((frame.pts, frame.width, frame.height), (at, 64, 48));
    assert_eq!(frame.rgba, expected.rgba);
    before.unchanged(fixture);
    drop((original, player, current, previous, worker));
    owned.close();
}
