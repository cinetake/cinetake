//! Held-worker batch lifecycle acceptance, derived from the frozen source candidate.
use super::*;
use std::sync::atomic::AtomicUsize;

const WAIT: Duration = Duration::from_secs(10);

/// Retains this fixture's generated inputs on unwind. Manager ownership below is
/// declared afterwards, so its worker is released/joined before this owner drops.
struct OwnedFixture(Option<Fixture>);

impl OwnedFixture {
    fn new() -> Self {
        let mut fixture = Fixture::new();
        add_source(&mut fixture, MediaId(2));
        add_source(&mut fixture, MediaId(3));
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

fn add_source(fixture: &mut Fixture, id: MediaId) {
    let mut item = fixture.project.media[0].clone();
    item.id = id;
    item.path = fixture
        .directory
        .path()
        .join(format!("generated-{}.mkv", id.0));
    item.name = format!("Generated source {}", id.0);
    std::fs::copy(&fixture.project.media[0].path, &item.path).unwrap();
    fixture.project.media.push(item);
    fixture.library.sync(&fixture.project);
    fixture.settle_library();
}

fn requests(fixture: &Fixture, document: u64, ids: &[u64]) -> Vec<Request> {
    ids.iter()
        .map(|id| {
            fixture
                .library
                .proxy_request(document, MediaId(*id))
                .unwrap()
        })
        .collect()
}

fn source_bytes(fixture: &Fixture) -> Vec<(PathBuf, Vec<u8>)> {
    fixture
        .project
        .media
        .iter()
        .map(|item| (item.path.clone(), std::fs::read(&item.path).unwrap()))
        .collect()
}

fn assert_sources(bytes: &[(PathBuf, Vec<u8>)]) {
    for (path, bytes) in bytes {
        assert_eq!(&std::fs::read(path).unwrap(), bytes);
    }
}

/// The existing before_work seam counts every actual Manager worker entry. Only
/// the chosen ordinal waits; later workers never need another release signal.
/// No timing guess or source-size race establishes the held boundary.
struct OwnedManager {
    manager: Manager,
    count: Arc<AtomicUsize>,
    entered: crossbeam_channel::Receiver<usize>,
    release: crossbeam_channel::Sender<()>,
    held_ordinal: usize,
}

impl OwnedManager {
    fn new(mut manager: Manager, held_ordinal: usize) -> Self {
        let count = Arc::new(AtomicUsize::new(0));
        let worker_count = count.clone();
        let (entered, observed) = crossbeam_channel::unbounded();
        let (release, resume) = crossbeam_channel::bounded(1);
        manager.before_work = Some(Arc::new(move || {
            let ordinal = worker_count.fetch_add(1, Ordering::SeqCst) + 1;
            let _ = entered.send(ordinal);
            if ordinal == held_ordinal {
                // Drop always releases the owned gate, including test unwind.
                // A broken rendezvous becomes worker failure, never a quiet pass.
                resume
                    .recv_timeout(WAIT)
                    .expect("release the owned proxy worker");
            }
        }));
        Self {
            manager,
            count,
            entered: observed,
            release,
            held_ordinal,
        }
    }

    fn until_held(&mut self, fixture: &mut Fixture, document: u64) -> bool {
        let until = Instant::now() + WAIT;
        loop {
            fixture.library.poll(&fixture.ctx);
            self.manager
                .poll(document, &fixture.library, &fixture.project);
            if self
                .entered
                .try_iter()
                .any(|ordinal| ordinal == self.held_ordinal)
            {
                return true;
            }
            if Instant::now() >= until {
                return false;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn entries(&self) -> usize {
        self.count.load(Ordering::SeqCst)
    }

    fn drain(&mut self, fixture: &mut Fixture, document: u64) -> bool {
        let _ = self.release.try_send(());
        fixture.finish(&mut self.manager, document);
        let mut retired = self.manager.job.is_none() && !self.manager.busy();
        // Observe further ordinary polls before cleanup cancellation. Otherwise
        // cancel() in a test destructor could conceal pending work behind an
        // incorrect early busy=false. Three polls cover this fixture's groups.
        for _ in 0..3 {
            if !retired {
                break;
            }
            self.manager
                .poll(document, &fixture.library, &fixture.project);
            fixture.finish(&mut self.manager, document);
            retired &= self.manager.job.is_none() && !self.manager.busy();
        }
        // Even an incorrect early busy=false must not leak native work into
        // assertions/fixture teardown. Preserve the observed retirement boolean.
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

/// Move only the fixture's generated original out of the native worker's path.
/// Restoring before assertions preserves the original file's bytes/metadata.
struct HiddenSource {
    source: PathBuf,
    held: PathBuf,
    restored: bool,
}

impl HiddenSource {
    fn new(source: PathBuf) -> Self {
        let held = source.with_extension("held-source");
        std::fs::rename(&source, &held).unwrap();
        Self {
            source,
            held,
            restored: false,
        }
    }

    fn restore(&mut self) -> std::io::Result<()> {
        if !self.restored {
            std::fs::rename(&self.held, &self.source)?;
            self.restored = true;
        }
        Ok(())
    }
}

impl Drop for HiddenSource {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

#[test]
fn cancelling_before_dispatch_or_with_held_worker_never_starts_pending_sources() {
    for dispatch_first in [false, true] {
        let mut owned = OwnedFixture::new();
        let fixture = owned.get();
        let original = fixture.project.clone();
        let bytes = source_bytes(fixture);
        let mut worker = OwnedManager::new(Manager::default(), 1);
        worker
            .manager
            .start_batch(
                fixture.library.proxy_cache(),
                requests(fixture, 1, &[1, 2]),
                Profile::P360,
                Arc::new(|| {}),
            )
            .unwrap();
        let captured_without_dispatch = worker.entries() == 0 && worker.manager.job.is_none();
        let accepted_busy = worker.manager.busy();
        let held = !dispatch_first || worker.until_held(fixture, 1);
        worker.manager.cancel();
        worker.manager.poll(1, &fixture.library, &fixture.project);
        let busy_after_cancel = worker.manager.busy();
        let unfinished_slot = worker
            .manager
            .job
            .as_ref()
            .is_some_and(|job| !job.thread.is_finished());
        let rejected = if dispatch_first {
            worker.manager.start_with_profile(
                fixture.library.proxy_cache(),
                fixture.request(1),
                Profile::P1080,
                Arc::new(|| {}),
            ) == Err(Failure::Busy)
        } else {
            true
        };
        let retired = worker.drain(fixture, 1);
        let entered = worker.entries();
        let ready = [1, 2, 3].map(|id| worker.manager.ready_streams(MediaId(id)));
        drop(worker);
        // All gate/native owners have retired before behavior assertions.
        assert!(captured_without_dispatch && accepted_busy && held && retired);
        assert_eq!(busy_after_cancel, dispatch_first);
        assert_eq!(unfinished_slot, dispatch_first);
        assert!(rejected);
        assert_eq!(
            entered,
            usize::from(dispatch_first),
            "no later accepted item may dispatch after Cancel"
        );
        assert_eq!(ready, [0, 0, 0]);
        assert_eq!(fixture.project, original);
        assert_sources(&bytes);
        owned.close();
    }
}

#[test]
fn removed_or_reloaded_second_source_is_skipped_while_other_captured_sources_continue() {
    for reload in [false, true] {
        let mut owned = OwnedFixture::new();
        let fixture = owned.get();
        let bytes = source_bytes(fixture);
        let second_generation = fixture.library.get(MediaId(2)).unwrap().generation();
        let mut worker = OwnedManager::new(Manager::default(), 1);
        worker
            .manager
            .start_batch(
                fixture.library.proxy_cache(),
                requests(fixture, 1, &[1, 2, 3]),
                Profile::P360,
                Arc::new(|| {}),
            )
            .unwrap();
        let held = worker.until_held(fixture, 1);
        let source = fixture
            .project
            .media
            .iter()
            .find(|item| item.id == MediaId(2))
            .unwrap()
            .path
            .clone();
        if reload {
            fixture.library.reload_path(&fixture.project, &source);
            fixture.settle_library();
        } else {
            // Deliberately retain the library entry: root membership is authority.
            fixture.project.media.retain(|item| item.id != MediaId(2));
        }
        let changed = if reload {
            fixture.library.get(MediaId(2)).unwrap().generation() > second_generation
        } else {
            fixture.project.media(MediaId(2)).is_none() && fixture.library.get(MediaId(2)).is_some()
        };
        worker.manager.poll(1, &fixture.library, &fixture.project);
        let first_still_owned = worker.entries() == 1
            && worker.manager.job.as_ref().is_some_and(|job| {
                !job.thread.is_finished()
                    && !job.cancel.load(Ordering::Acquire)
                    && job
                        .request
                        .as_ref()
                        .is_some_and(|request| request.media == MediaId(1))
            });
        let retired = worker.drain(fixture, 1);
        let entered = worker.entries();
        let ready = [1, 2, 3].map(|id| worker.manager.ready_streams(MediaId(id)));
        let profiles = [1, 3].map(|id| worker.manager.profile(MediaId(id)));
        drop(worker);
        assert!(held && changed && first_still_owned && retired);
        assert_eq!(
            entered, 2,
            "the stale second source must not enter native work or retry"
        );
        assert_eq!(ready, [1, 0, 1]);
        assert_eq!(profiles, [Some(Profile::P360); 2]);
        assert_sources(&bytes);
        owned.close();
    }
}

#[test]
fn new_document_with_same_media_ids_cancels_before_old_native_retirement() {
    let mut owned = OwnedFixture::new();
    let fixture = owned.get();
    let original = fixture.project.clone();
    let bytes = source_bytes(fixture);
    let mut worker = OwnedManager::new(Manager::default(), 1);
    worker
        .manager
        .start_batch(
            fixture.library.proxy_cache(),
            requests(fixture, 11, &[1, 2, 3]),
            Profile::P1080,
            Arc::new(|| {}),
        )
        .unwrap();
    let held = worker.until_held(fixture, 11);
    // Isolate document identity: numeric IDs, paths, metadata and library
    // generations deliberately remain equal. This is a manager-level probe,
    // not a claimed execution of EditorApp::load_document.
    worker.manager.poll(12, &fixture.library, &fixture.project);
    let cancelled_before_retirement = worker
        .manager
        .job
        .as_ref()
        .is_some_and(|job| !job.thread.is_finished() && job.cancel.load(Ordering::Acquire));
    let held_busy = worker.manager.busy();
    let before_release = worker.entries();
    let refused_new_owner = worker.manager.start_batch(
        fixture.library.proxy_cache(),
        requests(fixture, 12, &[2]),
        Profile::P360,
        Arc::new(|| {}),
    ) == Err(Failure::Busy);
    let retired = worker.drain(fixture, 12);
    let entered = worker.entries();
    let ready = [1, 2, 3].map(|id| worker.manager.ready_streams(MediaId(id)));
    drop(worker);
    assert!(held && cancelled_before_retirement && held_busy && refused_new_owner && retired);
    assert_eq!(before_release, 1);
    assert_eq!(
        entered, 1,
        "old pending records cannot rebind to equal numeric IDs in document 12"
    );
    assert_eq!(ready, [0, 0, 0]);
    assert_eq!(fixture.project, original);
    assert_sources(&bytes);
    owned.close();
}

#[test]
fn only_explicit_sources_dispatch_after_project_reorder_and_late_import() {
    let mut owned = OwnedFixture::new();
    let fixture = owned.get();
    let bytes = source_bytes(fixture);
    let accepted_generations =
        [1, 3].map(|id| fixture.library.get(MediaId(id)).unwrap().generation());
    let mut worker = OwnedManager::new(Manager::default(), 1);
    worker
        .manager
        .start_batch(
            fixture.library.proxy_cache(),
            requests(fixture, 1, &[1, 3]),
            Profile::P1080,
            Arc::new(|| {}),
        )
        .unwrap();
    let held = worker.until_held(fixture, 1);
    let first_owner = worker
        .manager
        .job
        .as_ref()
        .and_then(|job| job.request.as_ref())
        .map(|request| request.media);
    add_source(fixture, MediaId(4));
    fixture.project.media.reverse();
    fixture.library.sync(&fixture.project);
    fixture.settle_library();
    let expected_project = fixture.project.clone();
    let generations_unchanged = [1, 3]
        .map(|id| fixture.library.get(MediaId(id)).unwrap().generation())
        == accepted_generations;
    let retired = worker.drain(fixture, 1);
    let entered = worker.entries();
    let ready = [1, 2, 3, 4].map(|id| worker.manager.ready_streams(MediaId(id)));
    let profiles = [1, 3].map(|id| worker.manager.profile(MediaId(id)));
    drop(worker);
    assert!(held && generations_unchanged && retired);
    assert_eq!(first_owner, Some(MediaId(1)));
    assert_eq!(
        entered, 2,
        "work is frozen to selected A/C, not all current project videos"
    );
    assert_eq!(ready, [1, 0, 1, 0]);
    assert_eq!(profiles, [Some(Profile::P1080); 2]);
    assert_eq!(fixture.project, expected_project);
    assert_sources(&bytes);
    owned.close();
}

#[test]
fn second_file_failure_preserves_old_ready_and_advances_once_to_third_source() {
    let mut owned = OwnedFixture::new();
    let fixture = owned.get();
    let original = fixture.project.clone();
    let bytes = source_bytes(fixture);
    let generation = fixture.library.get(MediaId(2)).unwrap().generation();
    let mut manager = Manager::default();
    manager
        .start(
            fixture.library.proxy_cache(),
            requests(fixture, 1, &[2]).remove(0),
            Arc::new(|| {}),
        )
        .unwrap();
    fixture.finish(&mut manager, 1);
    let previous = manager.proxy(MediaId(2), 0).unwrap();
    // Count only this new batch. The second worker is held before native/cache
    // work, after the first item's result has been adopted by normal poll.
    let mut worker = OwnedManager::new(manager, 2);
    worker
        .manager
        .start_batch(
            fixture.library.proxy_cache(),
            requests(fixture, 1, &[1, 2, 3]),
            Profile::P360,
            Arc::new(|| {}),
        )
        .unwrap();
    let held = worker.until_held(fixture, 1);
    let old_during_job = worker.manager.proxy(MediaId(2), 0);
    let source = fixture
        .project
        .media
        .iter()
        .find(|item| item.id == MediaId(2))
        .unwrap()
        .path
        .clone();
    let mut hidden = HiddenSource::new(source);
    let retired = worker.drain(fixture, 1);
    hidden.restore().unwrap();
    let entered = worker.entries();
    let failed = matches!(
        worker.manager.status(MediaId(2)),
        Status::Failed(Failure::Generation(_) | Failure::Storage(_))
    );
    let old_after_job = worker.manager.proxy(MediaId(2), 0);
    let profiles = [1, 2, 3].map(|id| worker.manager.profile(MediaId(id)));
    let ready = [1, 2, 3].map(|id| worker.manager.ready_streams(MediaId(id)));
    drop(worker);
    assert!(held && retired && failed);
    assert_eq!(
        entered, 3,
        "file-specific failure advances once and never retries the failed source"
    );
    assert_eq!(old_during_job, Some(previous.clone()));
    assert_eq!(old_after_job, Some(previous.clone()));
    assert_eq!(
        profiles,
        [
            Some(Profile::P360),
            Some(Profile::P720),
            Some(Profile::P360)
        ]
    );
    assert_eq!(ready, [1, 1, 1]);
    assert_eq!(
        fixture.library.get(MediaId(2)).unwrap().generation(),
        generation
    );
    assert_eq!(fixture.project, original);
    assert_sources(&bytes);
    drop(old_during_job);
    drop(old_after_job);
    drop(previous);
    owned.close();
}
