//! Original-API diagnostics copied from the frozen queue design candidate.
//! These positive controls distinguish safe refusal from queue-member choice.
//! Separate owned archives preserve actual inputs and reached stages on failure.

use super::*;
use crate::media_cache::{observation::Event, transaction::Stage};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Evidence {
    directory: failure_artifacts::FailureArtifacts,
}

impl Evidence {
    fn new(name: &str) -> Self {
        let out = Self {
            directory: failure_artifacts::FailureArtifacts::new("cinetake-ticket-evidence-"),
        };
        out.json("manifest.json", &serde_json::json!({
            "diagnostic": name,
            "frozen_draft_sha256": "158914CB55F778CADA0B2727CCE8F6D1850AEE806C6320451D764520B0F522DB",
            "installation_base": "a64bda042413889b12608e350a523d8e22087fd8",
            "compiled_test_source": "installed-source.rs",
            "scope": "original APIs; stage observations are not native-generation counts"
        }));
        std::fs::write(
            out.directory.path().join("installed-source.rs"),
            include_bytes!("ticket_alias_diagnostics.rs"),
        )
        .unwrap();
        out
    }

    fn json(&self, name: &str, value: &impl serde::Serialize) {
        std::fs::write(
            self.directory.path().join(name),
            serde_json::to_vec(value).unwrap(),
        )
        .unwrap();
    }

    fn stage(
        &self,
        name: &str,
        fixture: &Fixture,
        requests: &[&Request],
        values: serde_json::Value,
    ) {
        let destination = self.directory.path().join(name);
        std::fs::create_dir(&destination).unwrap();
        // Complete source bytes and literal serialized Project are copied now,
        // before the original fixture can close or unwind. Paths are not normalized.
        std::fs::copy(
            fixture.directory.path().join("generated.mkv"),
            destination.join("generated.mkv"),
        )
        .unwrap();
        std::fs::write(
            destination.join("project.json"),
            fixture.project.to_json(None).unwrap(),
        )
        .unwrap();
        let requests: Vec<_> = requests.iter().map(|request| serde_json::json!({
            "document": request.document,
            "media": request.media,
            "generation": request.generation,
            "path": request.path,
            "info": request.info,
            "has_refresh": request.refresh.is_some(),
            "current_predicate": request.current(request.document, &fixture.library, &fixture.project)
        })).collect();
        std::fs::write(
            destination.join("observations.json"),
            serde_json::to_vec(&serde_json::json!({
                "epoch": fixture.library.proxy_cache().proxy_epoch(),
                "requests": requests,
                "values": values
            }))
            .unwrap(),
        )
        .unwrap();
        let cache = fixture.directory.path().join("alias-diagnostic-cache");
        if cache.exists() {
            assert!(
                !fixture.library.is_busy() && !fixture.library.is_settling(),
                "archive only after this fixture's library work has settled"
            );
            // Manager-stage callers have already joined their Job via finish;
            // controlled_cache waited for the configure-prune completion event.
            // This private-fixture copy is not an atomic snapshot under other writers.
            copy_owned_tree(&cache, &destination.join("cache"));
        }
    }

    fn finish(self) {
        // Only an explicit test-run setting retains successful evidence as well.
        // Every destination is newly owned; no existing archive is overwritten.
        if let Some(parent) = std::env::var_os("CT_PROXY_TICKET_ARTIFACTS") {
            std::fs::create_dir_all(&parent).unwrap();
            let archive = tempfile::Builder::new()
                .prefix("ticket-diagnostic-")
                .tempdir_in(&parent)
                .unwrap();
            copy_owned_tree(self.directory.path(), archive.path());
            eprintln!("PROXY_TICKET_TEST_ARCHIVE={}", archive.keep().display());
        }
        self.directory.close().unwrap();
    }
}

fn copy_owned_tree(source: &std::path::Path, destination: &std::path::Path) {
    std::fs::create_dir_all(destination).unwrap();
    let mut files: Vec<_> = std::fs::read_dir(source)
        .unwrap()
        .map(Result::unwrap)
        .collect();
    files.sort_by_key(|entry| entry.file_name());
    for entry in files {
        let kind = entry.file_type().unwrap();
        assert!(!kind.is_symlink(), "generated evidence never follows links");
        let target = destination.join(entry.file_name());
        if kind.is_dir() {
            copy_owned_tree(&entry.path(), &target);
        } else {
            assert!(
                kind.is_file(),
                "generated evidence must be an ordinary file"
            );
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn controlled_cache(fixture: &mut Fixture) -> MediaCache {
    let cache = fixture.library.proxy_cache();
    let expected = cache.proxy_epoch().unwrap() + 1;
    let (finished, done) = crossbeam_channel::bounded(1);
    cache.set_observer(Arc::new(move |event| {
        if event == Event::PruneFinished(expected) {
            let _ = finished.send(());
        }
    }));
    fixture
        .library
        .configure_cache(Some(crate::media_cache::CacheConfig {
            directory: fixture.directory.path().join("alias-diagnostic-cache"),
            max_bytes: 4 * 1024 * 1024,
        }));
    done.recv_timeout(Duration::from_secs(10)).unwrap();
    cache.set_observer(Arc::new(|_| {}));
    cache
}

#[test]
fn diagnostic_undo_sync_restores_current_request_with_safely_rejected_superseded_ticket() {
    let evidence = Evidence::new("undo-sync-superseded-ticket");
    let mut fixture = Fixture::new();
    evidence.stage("00-initial", &fixture, &[], serde_json::json!({}));
    let cache = controlled_cache(&mut fixture);
    let mut alias = fixture.project.media[0].clone();
    alias.id = MediaId(2);
    fixture.project.media.push(alias);
    fixture.library.sync(&fixture.project);
    fixture.settle_library();
    evidence.stage("01-both-aliases", &fixture, &[], serde_json::json!({}));
    let source = fixture.project.media[0].path.clone();
    let source_bytes = std::fs::read(&source).unwrap();
    fixture.library.reload_path(&fixture.project, &source);
    fixture.settle_library();
    let original = fixture.library.proxy_request(1, MediaId(1)).unwrap();
    evidence.stage(
        "02-initial-reload",
        &fixture,
        &[&original],
        serde_json::json!({}),
    );
    assert!(original.refresh.is_some());

    // Use the actual history owner and the actual library sync path. A matching
    // entry may outlive removal; Undo is not a fabricated Request or generation.
    let mut editor = crate::scoped_editor::ScopedEditor::new(fixture.project.clone());
    editor
        .apply("Remove one alias", |project| {
            project.media.retain(|item| item.id != MediaId(1));
            Ok::<_, ()>(())
        })
        .unwrap();
    fixture.project = editor.root_project().clone();
    fixture.library.sync(&fixture.project);
    evidence.stage(
        "03-removed",
        &fixture,
        &[&original],
        serde_json::json!({
            "undo_id": editor.undo_id(), "redo_id": editor.redo_id()
        }),
    );
    assert!(fixture.library.get(MediaId(1)).is_some());
    fixture.library.reload_path(&fixture.project, &source);
    fixture.settle_library();
    evidence.stage(
        "04-survivor-reloaded",
        &fixture,
        &[&original],
        serde_json::json!({}),
    );
    assert!(editor.undo());
    fixture.project = editor.root_project().clone();
    fixture.library.sync(&fixture.project);
    fixture.settle_library();

    let stale = fixture.library.proxy_request(1, MediaId(1)).unwrap();
    let current = fixture.library.proxy_request(1, MediaId(2)).unwrap();
    evidence.stage(
        "05-restored-by-undo",
        &fixture,
        &[&stale, &current],
        serde_json::json!({
            "undo_id": editor.undo_id(), "redo_id": editor.redo_id()
        }),
    );
    assert!(stale.current(1, &fixture.library, &fixture.project));
    assert!(current.current(1, &fixture.library, &fixture.project));
    assert_eq!(stale.generation, original.generation);
    assert!(stale.refresh.is_some() && current.refresh.is_some());
    assert_eq!(stale.path, current.path);
    assert_eq!(stale.info, current.info);
    let before_project = fixture.project.clone();
    let before_epoch = cache.proxy_epoch();

    // Observe the actual cache transaction, without replacing its result or
    // exposing ticket internals. Lower-cache rejection is expected and safe.
    let admitted = Arc::new(AtomicUsize::new(0));
    let observed = admitted.clone();
    cache.set_observer(Arc::new(move |event| {
        if event == Event::Acquired(Stage::Initial) {
            observed.fetch_add(1, Ordering::SeqCst);
        }
    }));
    let mut manager = Manager::default();
    manager
        .start(cache.clone(), stale.clone(), Arc::new(|| {}))
        .unwrap();
    fixture.finish(&mut manager, 1);
    cache.set_observer(Arc::new(|_| {}));
    let refused = manager.status(MediaId(1));
    let refused_ready = manager.ready_streams(MediaId(1));
    let refusal_transactions = admitted.load(Ordering::SeqCst);
    evidence.stage(
        "06-stale-attempt-retired",
        &fixture,
        &[&stale, &current],
        serde_json::json!({
            "status": format!("{refused:?}"),
            "ready_streams": refused_ready,
            "initial_acquisitions": refusal_transactions
        }),
    );

    // A separately selected current captured alias can still complete without
    // any new Reload/ticket. This is the proposed queue survivor-choice witness.
    manager
        .start(cache.clone(), current.clone(), Arc::new(|| {}))
        .unwrap();
    fixture.finish(&mut manager, 1);
    let completed = manager.status(MediaId(2));
    let first = manager.proxy(MediaId(1), 0);
    let second = manager.proxy(MediaId(2), 0);
    let shared = first.is_some() && first == second;
    evidence.stage(
        "07-current-attempt-retired",
        &fixture,
        &[&stale, &current],
        serde_json::json!({
            "status": format!("{completed:?}"),
            "shared_ready": shared,
            "first_descriptor": format!("{first:?}"),
            "second_descriptor": format!("{second:?}"),
            "original_refusal": format!("{refused:?}"),
            "original_refusal_ready_streams": refused_ready,
            "original_initial_acquisitions": refusal_transactions
        }),
    );
    assert_eq!(fixture.project, before_project);
    assert_eq!(cache.proxy_epoch(), before_epoch);
    assert_eq!(std::fs::read(&source).unwrap(), source_bytes);
    for request in [&stale, &current] {
        assert_eq!(
            fixture.library.get(request.media).unwrap().generation(),
            request.generation
        );
    }
    drop((first, second, original, stale, current, cache));
    fixture.close(manager);

    assert_eq!(
        refusal_transactions, 1,
        "one real Initial cache transaction"
    );
    assert_eq!(refused, Status::Failed(Failure::Stale));
    assert_eq!(
        refused_ready, 0,
        "safe refusal: no stale ready association was adopted"
    );
    assert!(matches!(
        completed,
        Status::Ready {
            streams: 1,
            unsupported: 0
        }
    ));
    assert!(
        shared,
        "the separately captured current member succeeds for the alias group"
    );
    evidence.finish();
}

#[test]
fn diagnostic_none_alias_uses_prior_revision_while_selected_failed_reload_ticket_can_recover() {
    use std::io::Read;

    let evidence = Evidence::new("none-versus-failed-reload-ticket");
    let mut fixture = Fixture::new();
    evidence.stage("00-initial", &fixture, &[], serde_json::json!({}));
    let cache = controlled_cache(&mut fixture);
    let source = fixture.project.media[0].path.clone();
    let info = fixture.project.media[0].info.clone();
    let source_bytes = std::fs::read(&source).unwrap();
    let publications = Arc::new(AtomicUsize::new(0));
    let observed = publications.clone();
    cache.set_observer(Arc::new(move |event| {
        if event == Event::RevisionPublished {
            observed.fetch_add(1, Ordering::SeqCst);
        }
    }));
    let seed = cache
        .proxy_video(&source, &info, 0, None, &|| false, |_| {})
        .unwrap();
    let seed_bytes = std::fs::read(&seed.path).unwrap();
    let seed_publications = publications.load(Ordering::SeqCst);
    evidence.stage(
        "01-seeded",
        &fixture,
        &[],
        serde_json::json!({
            "revision_publications": seed_publications, "seed_path": seed.path
        }),
    );
    assert_eq!(
        seed_publications, 1,
        "fresh controlled cache has one real revision"
    );

    // Cause an actual unpublished ordinary Reload preparation failure, leaving
    // the old persisted revision valid. Release the independent lock before any
    // Manager generation and before behavior assertions.
    {
        let mut external = std::fs::File::options()
            .read(true)
            .write(true)
            .open(
                fixture
                    .directory
                    .path()
                    .join("alias-diagnostic-cache/.ct-budget-v1"),
            )
            .unwrap();
        let mut magic = [0_u8; 8];
        external.read_exact(&mut magic).unwrap();
        assert_eq!(&magic, b"CTBUDG01");
        external.try_lock().unwrap();
        fixture.library.reload_path(&fixture.project, &source);
        fixture.settle_library();
    }
    let refreshed = fixture.library.proxy_request(1, MediaId(1)).unwrap();
    evidence.stage(
        "02-reload-lock-released",
        &fixture,
        &[&refreshed],
        serde_json::json!({
            "revision_publications": publications.load(Ordering::SeqCst)
        }),
    );
    assert!(refreshed.refresh.is_some());
    assert_eq!(publications.load(Ordering::SeqCst), seed_publications);
    // Ordinary observation must still fail to publish using that Failed ticket
    // after contention ends. This establishes the preparation state by behavior.
    let computed = std::cell::Cell::new(0);
    for value in [71, 73] {
        let waveform = cache
            .waveform_with_ticket(&source, 99, 100, refreshed.refresh.as_ref(), || {
                computed.set(computed.get() + 1);
                Ok(ct_media::Waveform {
                    buckets_per_second: 100,
                    peaks: vec![value; 100],
                })
            })
            .unwrap();
        assert_eq!(waveform.peaks, vec![value; 100]);
    }
    evidence.stage(
        "03-observe-failed-preparation",
        &fixture,
        &[&refreshed],
        serde_json::json!({
            "ordinary_compute_count": computed.get(),
            "revision_publications": publications.load(Ordering::SeqCst)
        }),
    );
    assert_eq!(computed.get(), 2);
    assert_eq!(publications.load(Ordering::SeqCst), seed_publications);

    // Ordinary import suppresses duplicate exact paths. Use the supported model
    // alias + sync path; the newly tracked alias has no explicit-refresh ticket.
    let mut alias = fixture.project.media[0].clone();
    alias.id = MediaId(2);
    fixture.project.media.push(alias);
    fixture.library.sync(&fixture.project);
    fixture.settle_library();
    let plain = fixture.library.proxy_request(1, MediaId(2)).unwrap();
    evidence.stage(
        "04-none-alias-synced",
        &fixture,
        &[&plain, &refreshed],
        serde_json::json!({
            "revision_publications": publications.load(Ordering::SeqCst)
        }),
    );
    assert!(plain.refresh.is_none());
    assert!(plain.current(1, &fixture.library, &fixture.project));
    assert!(refreshed.current(1, &fixture.library, &fixture.project));
    assert_eq!(plain.path, refreshed.path);
    assert_eq!(plain.info, refreshed.info);
    let before_project = fixture.project.clone();
    let epoch = cache.proxy_epoch();

    let mut manager = Manager::default();
    manager
        .start(cache.clone(), plain.clone(), Arc::new(|| {}))
        .unwrap();
    fixture.finish(&mut manager, 1);
    let plain_outcome = manager.status(MediaId(2));
    let after_plain = publications.load(Ordering::SeqCst);
    evidence.stage(
        "05-none-manager-retired",
        &fixture,
        &[&plain, &refreshed],
        serde_json::json!({
            "status": format!("{plain_outcome:?}"), "revision_publications": after_plain
        }),
    );
    let hit_progress = std::cell::Cell::new(0);
    let prior_hit = cache
        .proxy_video(&source, &info, 0, None, &|| false, |_| {
            hit_progress.set(hit_progress.get() + 1);
        })
        .unwrap();
    let hit_is_prior = prior_hit.path == seed.path;
    evidence.stage(
        "06-followup-cache-hit",
        &fixture,
        &[&plain, &refreshed],
        serde_json::json!({
            "probe_progress": hit_progress.get(), "probe_is_prior": hit_is_prior,
            "probe_path": prior_hit.path, "seed_path": seed.path
        }),
    );

    manager
        .start(cache.clone(), refreshed.clone(), Arc::new(|| {}))
        .unwrap();
    fixture.finish(&mut manager, 1);
    let refreshed_outcome = manager.status(MediaId(1));
    let after_refreshed = publications.load(Ordering::SeqCst);
    evidence.stage(
        "07-refreshed-manager-retired",
        &fixture,
        &[&plain, &refreshed],
        serde_json::json!({
            "status": format!("{refreshed_outcome:?}"), "revision_publications": after_refreshed
        }),
    );
    let recovered = cache
        .proxy_video(
            &source,
            &info,
            0,
            refreshed.refresh.as_ref(),
            &|| false,
            |_| panic!("the real Manager already published the recovered bundle"),
        )
        .unwrap();
    let recovered_is_new = recovered.path != seed.path;
    cache
        .waveform_with_ticket(&source, 99, 100, refreshed.refresh.as_ref(), || {
            Ok(ct_media::Waveform {
                buckets_per_second: 100,
                peaks: vec![79; 100],
            })
        })
        .unwrap();
    let reuse = cache
        .waveform_with_ticket(&source, 99, 100, refreshed.refresh.as_ref(), || {
            panic!("the original captured ticket must retain recovered authority")
        })
        .unwrap();
    cache.set_observer(Arc::new(|_| {}));
    evidence.stage(
        "08-recovered-before-cleanup",
        &fixture,
        &[&plain, &refreshed],
        serde_json::json!({
            "plain_status": format!("{plain_outcome:?}"),
            "refreshed_status": format!("{refreshed_outcome:?}"),
            "seed_publications": seed_publications,
            "after_plain_publications": after_plain,
            "after_refreshed_publications": after_refreshed,
            "hit_probe_progress": hit_progress.get(),
            "hit_is_prior": hit_is_prior,
            "recovered_is_new": recovered_is_new,
            "seed_path": seed.path,
            "recovered_path": recovered.path,
            "reused_waveform": reuse.peaks
        }),
    );
    assert_eq!(reuse.peaks, vec![79; 100]);
    assert_eq!(cache.proxy_epoch(), epoch);
    assert_eq!(fixture.project, before_project);
    assert_eq!(std::fs::read(&source).unwrap(), source_bytes);
    assert_eq!(
        std::fs::read(&seed.path).unwrap(),
        seed_bytes,
        "held old bundle remains intact"
    );
    for request in [&plain, &refreshed] {
        assert_eq!(
            fixture.library.get(request.media).unwrap().generation(),
            request.generation
        );
    }
    drop((seed, prior_hit, recovered, plain, refreshed, cache));
    fixture.close(manager);

    assert!(matches!(
        plain_outcome,
        Status::Ready {
            streams: 1,
            unsupported: 0
        }
    ));
    assert_eq!(
        after_plain, seed_publications,
        "None did not retry the selected Reload association"
    );
    assert!(hit_is_prior);
    assert_eq!(
        hit_progress.get(),
        0,
        "the prior revision supplies a true native cache hit"
    );
    assert!(matches!(
        refreshed_outcome,
        Status::Ready {
            streams: 1,
            unsupported: 0
        }
    ));
    assert_eq!(after_refreshed, seed_publications + 1);
    assert!(recovered_is_new);
    // This diagnoses revision/ticket choice with unchanged source pixels. It is
    // not evidence that an external in-place source mutation was adopted safely.
    evidence.finish();
}
