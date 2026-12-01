//! Batch admission and captured alias/cache authority acceptance.
use super::*;
use crate::media_cache::{CacheConfig, observation::Event};
use std::sync::atomic::AtomicUsize;

const DOCUMENT: u64 = 17;
const WAIT: Duration = Duration::from_secs(10);

/// The native owner is declared after this owner in each test and retires first.
/// On unwind this keeps the actual generated fixture and its literal JSON files.
struct OwnedFixture(Option<Fixture>);

impl OwnedFixture {
    fn new() -> Self {
        let fixture = Fixture::new();
        archive_project(&fixture, "initial-project.json");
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

fn archive_project(fixture: &Fixture, name: &str) {
    std::fs::write(
        fixture.directory.path().join(name),
        fixture.project.to_json(None).unwrap(),
    )
    .unwrap();
}

struct Snapshot {
    project: Project,
    json: String,
    sources: Vec<(PathBuf, Vec<u8>)>,
}

impl Snapshot {
    fn new(fixture: &Fixture, name: &str) -> Self {
        archive_project(fixture, name);
        let mut sources = Vec::new();
        for item in &fixture.project.media {
            if !sources.iter().any(|(path, _)| path == &item.path) {
                sources.push((item.path.clone(), std::fs::read(&item.path).unwrap()));
            }
        }
        Self {
            project: fixture.project.clone(),
            json: fixture.project.to_json(None).unwrap(),
            sources,
        }
    }

    fn unchanged(&self, fixture: &Fixture) {
        assert_eq!(fixture.project, self.project);
        assert_eq!(fixture.project.to_json(None).unwrap(), self.json);
        for (path, bytes) in &self.sources {
            assert_eq!(&std::fs::read(path).unwrap(), bytes);
        }
    }
}

fn add_aliases(fixture: &mut Fixture, ids: impl IntoIterator<Item = u64>) {
    let original = fixture.project.media[0].clone();
    for value in ids {
        let mut alias = original.clone();
        alias.id = MediaId(value);
        alias.name = format!("Generated alias {value}");
        fixture.project.media.push(alias);
    }
    fixture.library.sync(&fixture.project);
    fixture.settle_library();
}

fn add_second_source(fixture: &mut Fixture) {
    let mut item = fixture.project.media[0].clone();
    item.id = MediaId(2);
    item.path = fixture.directory.path().join("generated-second.mkv");
    item.name = "Generated second source".into();
    std::fs::copy(&fixture.project.media[0].path, &item.path).unwrap();
    fixture.project.media.push(item);
    fixture.library.sync(&fixture.project);
    fixture.settle_library();
}

fn requests(fixture: &Fixture, ids: impl IntoIterator<Item = u64>) -> Vec<Request> {
    ids.into_iter()
        .map(|id| {
            fixture
                .library
                .proxy_request(DOCUMENT, MediaId(id))
                .unwrap()
        })
        .collect()
}

/// Counts actual Manager worker entries. The hold is before media work, not
/// inside FFmpeg. These fixtures contain no Manager-owned cleanup job.
struct OwnedManager {
    manager: Manager,
    count: Arc<AtomicUsize>,
    entered: crossbeam_channel::Receiver<usize>,
    release: crossbeam_channel::Sender<()>,
}

impl OwnedManager {
    fn new(mut manager: Manager, hold_first: bool) -> Self {
        let count = Arc::new(AtomicUsize::new(0));
        let counted = count.clone();
        let (entered, observed) = crossbeam_channel::unbounded();
        let (release, resume) = crossbeam_channel::bounded(1);
        manager.before_work = Some(Arc::new(move || {
            let ordinal = counted.fetch_add(1, Ordering::SeqCst) + 1;
            let _ = entered.send(ordinal);
            if hold_first && ordinal == 1 {
                resume.recv_timeout(WAIT).expect("release the owned worker");
            }
        }));
        Self {
            manager,
            count,
            entered: observed,
            release,
        }
    }

    fn start(&mut self, fixture: &Fixture, selected: Vec<Request>) -> Result<(), Failure> {
        self.manager.start_batch(
            fixture.library.proxy_cache(),
            selected,
            Profile::P360,
            Arc::new(|| {}),
        )
    }

    fn first_poll_and_hold(&mut self, fixture: &mut Fixture) -> bool {
        fixture.library.poll(&fixture.ctx);
        self.manager
            .poll(DOCUMENT, &fixture.library, &fixture.project);
        self.entered.recv_timeout(WAIT).ok() == Some(1)
    }

    fn entries(&self) -> usize {
        self.count.load(Ordering::SeqCst)
    }

    fn drain(&mut self, fixture: &mut Fixture) -> bool {
        let _ = self.release.try_send(());
        fixture.finish(&mut self.manager, DOCUMENT);
        let mut retired = !self.manager.busy() && self.manager.job.is_none();
        // Observe ordinary subsequent polls before fallback cancellation so a
        // falsely idle queue cannot conceal later pending dispatch in Drop.
        for _ in 0..3 {
            if !retired {
                break;
            }
            self.manager
                .poll(DOCUMENT, &fixture.library, &fixture.project);
            fixture.finish(&mut self.manager, DOCUMENT);
            retired &= !self.manager.busy() && self.manager.job.is_none();
        }
        if self.manager.job.is_some() {
            self.manager.cancel();
            if let Some(job) = self.manager.job.take() {
                let _ = job.thread.join();
            }
        }
        self.manager.before_work = None;
        retired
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

#[test]
fn admission_counts_selected_aliases_at_127_128_129_before_source_coalescing() {
    let mut owned = OwnedFixture::new();
    let fixture = owned.get();
    add_aliases(fixture, 2..=129);
    let before = Snapshot::new(fixture, "admission-project.json");
    let epoch = fixture.library.proxy_cache().proxy_epoch();
    let selected = requests(fixture, 1..=129);
    let generations: Vec<_> = selected.iter().map(|r| (r.media, r.generation)).collect();

    for count in [127_usize, 128, 129] {
        // Seed through the existing single-source API. Refusal must preserve
        // already usable descriptors, not merely leave an empty manager empty.
        let mut seeded = Manager::default();
        fixture.generate(&mut seeded, DOCUMENT);
        let old = seeded.proxy(MediaId(1), 0).unwrap();
        let mut worker = OwnedManager::new(seeded, false);
        let result = worker.start(fixture, selected[..count].to_vec());
        let no_eager_job = worker.manager.job.is_none();
        let busy_after_acceptance = worker.manager.busy();
        let retired = worker.drain(fixture);
        let entries = worker.entries();

        assert!(retired && no_eager_job);
        if count <= 128 {
            assert!(
                result.is_ok(),
                "exact admitted entry count {count}: {result:?}"
            );
            assert!(busy_after_acceptance);
            assert_eq!(entries, 1, "aliases coalesce only after entry admission");
            for request in &selected[..count] {
                assert_eq!(worker.manager.profile(request.media), Some(Profile::P360));
                assert!(worker.manager.proxy(request.media, 0).is_some());
            }
        } else {
            assert!(
                result.is_err(),
                "129 selected aliases must be refused atomically"
            );
            assert!(!busy_after_acceptance);
            assert_eq!(entries, 0, "no accepted prefix may enter a worker");
            assert_eq!(worker.manager.proxy(MediaId(1), 0).as_ref(), Some(&old));
            for request in &selected {
                assert_eq!(worker.manager.profile(request.media), Some(Profile::P720));
            }
        }
        before.unchanged(fixture);
        assert_eq!(fixture.library.proxy_cache().proxy_epoch(), epoch);
        for (id, generation) in &generations {
            assert_eq!(fixture.library.get(*id).unwrap().generation(), *generation);
        }
        drop(worker);
    }
    owned.close();
}

#[test]
fn duplicate_selected_media_id_is_refused_without_a_prefix_or_ready_replacement() {
    let mut owned = OwnedFixture::new();
    let fixture = owned.get();
    let before = Snapshot::new(fixture, "duplicate-project.json");
    let mut seeded = Manager::default();
    fixture.generate(&mut seeded, DOCUMENT);
    let old = seeded.proxy(MediaId(1), 0).unwrap();
    let selected = fixture.request(DOCUMENT);
    let mut worker = OwnedManager::new(seeded, false);
    let result = worker.start(fixture, vec![selected.clone(), selected]);
    let eager = worker.manager.job.is_some() || worker.manager.busy();
    let retired = worker.drain(fixture);
    assert!(retired);
    assert!(
        result.is_err(),
        "one MediaId cannot count as two explicit selections"
    );
    assert!(!eager);
    assert_eq!(worker.entries(), 0);
    assert_eq!(worker.manager.proxy(MediaId(1), 0).as_ref(), Some(&old));
    assert_eq!(worker.manager.profile(MediaId(1)), Some(Profile::P720));
    before.unchanged(fixture);
    drop(worker);
    drop(old);
    owned.close();
}

#[test]
fn surviving_captured_alias_authorizes_one_job_but_late_alias_does_not_replace_it() {
    let mut owned = OwnedFixture::new();
    let fixture = owned.get();
    add_aliases(fixture, [2]);
    let selected = requests(fixture, [1, 2]);
    let mut worker = OwnedManager::new(Manager::default(), true);
    worker.start(fixture, selected.clone()).unwrap();
    add_aliases(fixture, [3]);
    fixture.project.media.retain(|item| item.id != MediaId(1));
    fixture.library.sync(&fixture.project);
    let captured_survives = selected[1].current(DOCUMENT, &fixture.library, &fixture.project);
    let removed_stale = !selected[0].current(DOCUMENT, &fixture.library, &fixture.project);
    let before = Snapshot::new(fixture, "surviving-alias-project.json");
    let held = worker.first_poll_and_hold(fixture);
    let chosen = worker
        .manager
        .job
        .as_ref()
        .and_then(|job| job.request.as_ref())
        .map(|r| r.media);
    let retired = worker.drain(fixture);

    assert!(retired && held && captured_survives && removed_stale);
    assert_eq!(chosen, Some(MediaId(2)));
    assert_eq!(worker.entries(), 1);
    assert_eq!(worker.manager.ready_streams(MediaId(1)), 0);
    let ready = worker.manager.proxy(MediaId(2), 0);
    assert!(ready.is_some());
    // Normal alias adoption may share the completed representation with a late
    // member. It must not turn that late member into the dispatch authority.
    assert_eq!(worker.manager.proxy(MediaId(3), 0), ready);
    before.unchanged(fixture);
    drop(worker);
    drop(ready);
    owned.close();
}

#[test]
fn only_a_late_alias_remaining_cannot_authorize_any_accepted_source_job() {
    let mut owned = OwnedFixture::new();
    let fixture = owned.get();
    add_aliases(fixture, [2]);
    let selected = requests(fixture, [1, 2]);
    let mut worker = OwnedManager::new(Manager::default(), false);
    worker.start(fixture, selected.clone()).unwrap();
    add_aliases(fixture, [3]);
    fixture.project.media.retain(|item| item.id == MediaId(3));
    fixture.library.sync(&fixture.project);
    let stale = selected
        .iter()
        .all(|r| !r.current(DOCUMENT, &fixture.library, &fixture.project));
    let late = fixture.library.proxy_request(DOCUMENT, MediaId(3)).unwrap();
    let current_late = late.current(DOCUMENT, &fixture.library, &fixture.project);
    let before = Snapshot::new(fixture, "only-late-alias-project.json");
    let retired = worker.drain(fixture);

    assert!(retired && stale && current_late);
    assert_eq!(
        worker.entries(),
        0,
        "unselected alias cannot revive stale accepted ownership"
    );
    for id in [1, 2, 3] {
        assert_eq!(worker.manager.ready_streams(MediaId(id)), 0);
    }
    before.unchanged(fixture);
    drop(worker);
    owned.close();
}

#[test]
fn captured_current_refresh_authority_precedes_an_earlier_selected_none_alias() {
    let mut owned = OwnedFixture::new();
    let fixture = owned.get();
    let source = fixture.project.media[0].path.clone();
    fixture.library.reload_path(&fixture.project, &source);
    fixture.settle_library();
    add_aliases(fixture, [2]);
    let selected = requests(fixture, [2, 1]);
    assert!(selected[0].refresh.is_none() && selected[1].refresh.is_some());
    let before = Snapshot::new(fixture, "some-before-none-project.json");
    let mut worker = OwnedManager::new(Manager::default(), true);
    worker.start(fixture, selected.clone()).unwrap();
    let held = worker.first_poll_and_hold(fixture);
    let chosen = worker
        .manager
        .job
        .as_ref()
        .and_then(|job| job.request.as_ref())
        .map(|r| (r.media, r.generation, r.refresh.is_some()));
    let retired = worker.drain(fixture);

    assert!(held && retired);
    assert_eq!(chosen, Some((MediaId(1), selected[1].generation, true)));
    assert_eq!(worker.entries(), 1);
    let first = worker.manager.proxy(MediaId(1), 0);
    assert!(first.is_some());
    assert_eq!(worker.manager.proxy(MediaId(2), 0), first);
    for request in &selected {
        assert_eq!(
            fixture.library.get(request.media).unwrap().generation(),
            request.generation
        );
    }
    before.unchanged(fixture);
    drop(worker);
    drop(first);
    owned.close();
}

#[test]
fn superseded_selected_some_cannot_fall_back_to_none_or_borrow_a_new_alias_ticket() {
    let mut owned = OwnedFixture::new();
    let fixture = owned.get();
    let source = fixture.project.media[0].path.clone();
    fixture.library.reload_path(&fixture.project, &source);
    fixture.settle_library();
    add_aliases(fixture, [2]);
    let selected = requests(fixture, [2, 1]);
    assert!(selected[0].refresh.is_none() && selected[1].refresh.is_some());
    let mut worker = OwnedManager::new(Manager::default(), false);
    worker.start(fixture, selected.clone()).unwrap();
    add_aliases(fixture, [3]);

    // Actual history and library operations leave the two captured entries
    // generation-current while an unselected alias supersedes the Some ticket.
    let mut editor = crate::scoped_editor::ScopedEditor::new(fixture.project.clone());
    editor
        .apply("Remove selected aliases", |project| {
            project.media.retain(|item| item.id == MediaId(3));
            Ok::<_, ()>(())
        })
        .unwrap();
    fixture.project = editor.root_project().clone();
    fixture.library.sync(&fixture.project);
    archive_project(fixture, "none-fallback-removed.json");
    fixture.library.reload_path(&fixture.project, &source);
    fixture.settle_library();
    archive_project(fixture, "none-fallback-reloaded-unselected.json");
    assert!(editor.undo());
    fixture.project = editor.root_project().clone();
    fixture.library.sync(&fixture.project);
    fixture.settle_library();
    let structurally_current = selected
        .iter()
        .all(|r| r.current(DOCUMENT, &fixture.library, &fixture.project));
    let late_has_some = fixture
        .library
        .proxy_request(DOCUMENT, MediaId(3))
        .unwrap()
        .refresh
        .is_some();
    let before = Snapshot::new(fixture, "none-fallback-restored-project.json");
    let retired = worker.drain(fixture);

    assert!(retired && structurally_current && late_has_some);
    assert_eq!(
        worker.entries(),
        0,
        "expired explicit authority must skip before native admission"
    );
    for request in &selected {
        assert_eq!(
            fixture.library.get(request.media).unwrap().generation(),
            request.generation
        );
    }
    for id in [1, 2, 3] {
        assert_eq!(worker.manager.ready_streams(MediaId(id)), 0);
    }
    before.unchanged(fixture);
    drop(worker);
    owned.close();
}

#[test]
fn equal_cache_configuration_continues_but_changed_epoch_cancels_before_retirement() {
    for changed in [false, true] {
        let mut owned = OwnedFixture::new();
        let fixture = owned.get();
        add_second_source(fixture);
        let selected = requests(fixture, [1, 2]);
        let before = Snapshot::new(fixture, "cache-config-project.json");
        let cache = fixture.library.proxy_cache();
        let epoch = cache.proxy_epoch().unwrap();
        let mut worker = OwnedManager::new(Manager::default(), true);
        worker.start(fixture, selected.clone()).unwrap();
        let held = worker.first_poll_and_hold(fixture);
        let (finished, done) = crossbeam_channel::bounded(1);
        cache.set_observer(Arc::new(move |event| {
            if event == Event::PruneFinished(epoch + 1) {
                let _ = finished.try_send(());
            }
        }));
        fixture.library.configure_cache(Some(CacheConfig {
            directory: fixture.directory.path().join("cache"),
            max_bytes: if changed { 8 } else { 4 } * 1024 * 1024,
        }));
        let new_epoch = cache.proxy_epoch();
        let same_generation = selected
            .iter()
            .all(|r| fixture.library.get(r.media).unwrap().generation() == r.generation);
        worker
            .manager
            .poll(DOCUMENT, &fixture.library, &fixture.project);
        let cancelled_while_held = worker
            .manager
            .job
            .as_ref()
            .is_some_and(|job| job.cancel.load(Ordering::Acquire) && !job.thread.is_finished());
        let still_busy = worker.manager.busy();
        let refused = matches!(
            worker
                .manager
                .start(cache.clone(), selected[1].clone(), Arc::new(|| {}),),
            Err(Failure::Busy)
        );
        let retired = worker.drain(fixture);
        // Configuration pruning is a separate cache worker. Wait for its real
        // completion before generated-directory cleanup, without counting it as
        // a proxy Manager entry or requiring an arbitrary sleep.
        let pruned = !changed || done.recv_timeout(WAIT).is_ok();
        cache.set_observer(Arc::new(|_| {}));

        assert!(held && retired && same_generation && still_busy && refused && pruned);
        assert_eq!(new_epoch, Some(epoch + u64::from(changed)));
        assert_eq!(cancelled_while_held, changed);
        assert_eq!(worker.entries(), if changed { 1 } else { 2 });
        for id in [1, 2] {
            assert_eq!(
                worker.manager.ready_streams(MediaId(id)),
                usize::from(!changed)
            );
        }
        before.unchanged(fixture);
        drop(worker);
        owned.close();
    }
}

#[test]
fn different_cache_owner_with_equal_epoch_cannot_dispatch_library_requests() {
    let mut owned = OwnedFixture::new();
    let fixture = owned.get();
    let before = Snapshot::new(fixture, "different-cache-owner-project.json");
    let actual_cache = fixture.library.proxy_cache();
    let actual_epoch = actual_cache.proxy_epoch();
    let other = MediaCache::default();
    let (finished, done) = crossbeam_channel::bounded(1);
    other.set_observer(Arc::new(move |event| {
        if let Event::PruneFinished(_) = event {
            let _ = finished.try_send(());
        }
    }));
    // Identical configuration and numeric epoch do not establish the same owner.
    other.configure(Some(CacheConfig {
        directory: fixture.directory.path().join("cache"),
        max_bytes: 4 * 1024 * 1024,
    }));
    done.recv_timeout(WAIT).unwrap();
    other.set_observer(Arc::new(|_| {}));
    let equal_epoch = other.proxy_epoch() == actual_epoch;
    let selected = requests(fixture, [1]);
    let mut worker = OwnedManager::new(Manager::default(), false);
    worker
        .manager
        .start_batch(other, selected.clone(), Profile::P360, Arc::new(|| {}))
        .unwrap();
    let retired = worker.drain(fixture);

    assert!(retired && equal_epoch);
    assert_eq!(
        worker.entries(),
        0,
        "cache owner identity must be checked before dispatch"
    );
    assert_eq!(worker.manager.ready_streams(MediaId(1)), 0);
    assert_eq!(fixture.library.proxy_cache().proxy_epoch(), actual_epoch);
    assert_eq!(
        fixture.library.get(MediaId(1)).unwrap().generation(),
        selected[0].generation
    );
    before.unchanged(fixture);
    drop(worker);
    owned.close();
}
