//! Actual target-free commands with a held worker; generated files only.
use super::*;
use crate::{EditorApp, document::Document, ui::media_bin::commands::Command};
use std::sync::atomic::AtomicUsize;

struct Owner {
    app: EditorApp,
    release: crossbeam_channel::Sender<()>,
}

impl Drop for Owner {
    fn drop(&mut self) {
        let _ = self.release.try_send(());
        self.app.proxies.cancel();
        if let Some(job) = self.app.proxies.job.take() {
            let _ = job.thread.join();
        }
    }
}

#[test]
fn global_cancel_without_tile_selection_preserves_native_owner_and_history() {
    if crate::isolated_ui_test::run() {
        return;
    }
    // This independent archive outlives fixture.close and the final assertions.
    let evidence = failure_artifacts::FailureArtifacts::new("ct-batch-command-");
    let mut fixture = Fixture::new();
    let mut second = fixture.project.media[0].clone();
    second.id = MediaId(2);
    second.path = fixture.directory.path().join("second.mkv");
    std::fs::copy(&fixture.project.media[0].path, &second.path).unwrap();
    fixture.project.media.push(second);
    fixture.library.sync(&fixture.project);
    fixture.settle_library();
    for item in &fixture.project.media {
        std::fs::copy(
            &item.path,
            evidence.path().join(format!("source-{}.mkv", item.id.0)),
        )
        .unwrap();
    }
    let ctx = fixture.ctx.clone();
    let (release, resume) = crossbeam_channel::bounded(1);
    let (entered, observed) = crossbeam_channel::bounded(1);
    let count = Arc::new(AtomicUsize::new(0));
    let count_worker = count.clone();
    let mut owner = Owner {
        app: EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None),
        release,
    };
    let app = &mut owner.app;
    app.doc = Document::new(fixture.project.clone(), None);
    std::mem::swap(&mut app.media, &mut fixture.library);
    app.doc
        .checkpoint_recovery_in(&fixture.directory.path().join("autosave"))
        .unwrap();
    for name in ["Undo sentinel", "Redo sentinel"] {
        app.doc
            .editor
            .apply(name, |project| {
                project.media[0].name = name.into();
                Ok::<_, ()>(())
            })
            .unwrap();
    }
    assert!(app.doc.editor.undo());
    let project = app.root_project().clone();
    let json = project.to_json(None).unwrap();
    std::fs::write(evidence.path().join("original-project.json"), &json).unwrap();
    let history = (
        app.doc.instance_id(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.editor.revision(),
        app.doc.is_dirty(),
    );
    let bytes: Vec<_> = project
        .media
        .iter()
        .map(|item| std::fs::read(&item.path).unwrap())
        .collect();
    let requests: Vec<_> = [MediaId(1), MediaId(2)]
        .into_iter()
        .map(|id| app.media.proxy_request(app.doc.instance_id(), id).unwrap())
        .collect();
    let retry = requests[0].clone();
    let launch = Command::ALL
        .into_iter()
        .find(|command| command.stable_id() == "media.proxy.batch")
        .unwrap();
    let cancel = Command::ALL
        .into_iter()
        .find(|command| command.stable_id() == "media.proxy.batch-cancel")
        .unwrap();
    app.state.selected_media = None;
    app.state.selection.clear();
    let enabled_without_selection = launch.enabled(app) && launch.target(app).is_none();
    app.proxies.before_work = Some(Arc::new(move || {
        if count_worker.fetch_add(1, Ordering::SeqCst) == 0 {
            entered.send(()).unwrap();
            resume.recv_timeout(Duration::from_secs(10)).unwrap();
        }
    }));
    app.proxies
        .start_batch(
            app.media.proxy_cache(),
            requests,
            Profile::P360,
            Arc::new(|| {}),
        )
        .unwrap();
    app.sync_preview_proxies(&ctx);
    observed.recv_timeout(Duration::from_secs(10)).unwrap();
    let global_enabled = cancel.enabled(app) && cancel.target(app).is_none();
    let individual_disabled = !Command::CancelProxy.enabled_for(app, MediaId(1))
        && !Command::GenerateProxy.enabled_for(app, MediaId(1));
    cancel.execute(app, &ctx);
    let held = app.proxies.busy()
        && app.proxies.batch_active()
        && app
            .proxies
            .job
            .as_ref()
            .is_some_and(|job| job.cancel.load(Ordering::Acquire) && !job.thread.is_finished());
    let pending_stopped =
        app.proxies.batch_report().unwrap().rows[1].phase == BatchPhase::NotStarted;
    let restart = app
        .proxies
        .start(app.media.proxy_cache(), retry, Arc::new(|| {}));
    owner.release.send(()).unwrap();
    let until = Instant::now() + Duration::from_secs(10);
    while owner.app.proxies.busy() {
        owner.app.sync_preview_proxies(&ctx);
        assert!(Instant::now() < until, "cancelled batch did not retire");
        std::thread::sleep(Duration::from_millis(2));
    }
    for _ in 0..3 {
        owner.app.sync_preview_proxies(&ctx);
    }
    let app = &owner.app;
    let final_phases: Vec<_> = app
        .proxies
        .batch_report()
        .unwrap()
        .rows
        .iter()
        .map(|row| row.phase.clone())
        .collect();
    let cancelled_disabled = !cancel.enabled(app);
    let ready = [MediaId(1), MediaId(2)].map(|id| app.proxies.ready_streams(id));
    let history_after = (
        app.doc.instance_id(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.editor.revision(),
        app.doc.is_dirty(),
    );
    let unchanged = app.root_project() == &project
        && app.root_project().to_json(None).unwrap() == json
        && app.state.selected_media.is_none()
        && app.state.selection.is_empty()
        && project
            .media
            .iter()
            .zip(&bytes)
            .all(|(item, bytes)| std::fs::read(&item.path).unwrap() == *bytes);
    let joined = owner.app.proxies.job.is_none();
    drop(owner);
    fixture.close(Manager::default());
    // Behavioral oracles run only after release and actual worker retirement.
    assert!(enabled_without_selection && global_enabled && individual_disabled);
    assert!(held && pending_stopped && joined && cancelled_disabled);
    assert_eq!(restart, Err(Failure::Busy));
    assert_eq!(count.load(Ordering::SeqCst), 1, "pending work cannot retry");
    assert_eq!(ready, [0, 0]);
    assert_eq!(
        final_phases,
        vec![
            BatchPhase::Failed(Failure::Cancelled),
            BatchPhase::NotStarted
        ]
    );
    assert_eq!(history_after, history);
    assert!(unchanged);
    evidence.close().unwrap();
}
