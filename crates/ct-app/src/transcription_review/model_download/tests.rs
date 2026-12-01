use super::*;
use egui::accesskit::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use std::fs;
use std::time::Instant;
mod server;
use server::Source;

fn until(mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !condition() {
        assert!(
            Instant::now() < deadline,
            "owned download worker did not reach expected state"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn setup(parent: PathBuf, plan: Plan) -> Setup {
    let mut setup = Setup::default();
    setup.parent = Some(parent);
    setup.plan = plan;
    setup
}

fn begin(setup: &mut Setup) {
    assert!(setup.start(
        backend::ModelProfile::SmallQ8,
        Arc::new(()),
        Arc::new(|| {})
    ));
}

fn retired(setup: &mut Setup) {
    until(|| {
        let _ = setup.poll();
        !setup.busy()
    });
}

#[test]
fn verifies_exact_pair_and_refuses_bad_hash_short_and_oversize_responses() {
    for mode in 0..4 {
        let source = Source::new(false);
        let parent = tempfile::tempdir().unwrap();
        let mut plan = source.plan.clone();
        match mode {
            1 => plan.pins[0].sha = "0".repeat(64),
            2 => plan.pins[0].bytes += 1,
            3 => plan.pins[0].bytes -= 1,
            _ => {}
        }
        let mut setup = setup(parent.path().to_owned(), plan);
        assert_eq!(source.requests.load(Ordering::SeqCst), 0);
        begin(&mut setup);
        retired(&mut setup);
        if mode == 0 {
            assert_eq!(setup.status, Status::Saved, "{:?}", setup.error);
            for (name, body) in [MODEL_NAME, VAD_NAME].into_iter().zip(&source.bodies) {
                assert_eq!(
                    fs::read(parent.path().join(DIRECTORY).join(name)).unwrap(),
                    *body
                );
            }
            assert_eq!(fs::read_dir(parent.path()).unwrap().count(), 1);
        } else {
            assert_eq!(setup.status, Status::Failed);
            assert_eq!(fs::read_dir(parent.path()).unwrap().count(), 0);
        }
    }
}

#[test]
fn cancel_retires_owned_connection_before_restart_and_never_publishes_partial_files() {
    let source = Source::new(true);
    let parent = tempfile::tempdir().unwrap();
    let mut setup = setup(parent.path().to_owned(), source.plan.clone());
    begin(&mut setup);
    source.entered.recv_timeout(Duration::from_secs(5)).unwrap();
    setup.cancel();
    assert_eq!(setup.status, Status::Cancelling);
    assert!(setup.busy());
    assert!(!setup.start(
        backend::ModelProfile::SmallQ8,
        Arc::new(()),
        Arc::new(|| {})
    ));
    source.release.send(()).unwrap();
    retired(&mut setup);
    assert_eq!(setup.status, Status::Cancelled);
    assert_eq!(fs::read_dir(parent.path()).unwrap().count(), 0);
    begin(&mut setup);
    retired(&mut setup);
    assert_eq!(setup.status, Status::Saved, "{:?}", setup.error);
}

#[test]
fn existing_and_racing_destinations_preserve_user_files_without_clobber() {
    for racing in [false, true] {
        let source = Source::new(racing);
        let parent = tempfile::tempdir().unwrap();
        let target = parent.path().join(DIRECTORY);
        let mut setup = setup(parent.path().to_owned(), source.plan.clone());
        if racing {
            begin(&mut setup);
            source.entered.recv_timeout(Duration::from_secs(5)).unwrap();
        }
        fs::create_dir(&target).unwrap();
        fs::write(target.join("user.txt"), b"preserve exactly").unwrap();
        if racing {
            source.release.send(()).unwrap();
        } else {
            begin(&mut setup);
        }
        retired(&mut setup);
        assert_eq!(setup.status, Status::Failed);
        assert_eq!(
            fs::read(target.join("user.txt")).unwrap(),
            b"preserve exactly"
        );
        assert_eq!(fs::read_dir(&target).unwrap().count(), 1);
        assert_eq!(fs::read_dir(parent.path()).unwrap().count(), 1);
        if !racing {
            assert_eq!(source.requests.load(Ordering::SeqCst), 0);
        }
    }
}

#[test]
fn unexpected_staging_content_is_preserved_and_never_published() {
    let source = Source::new(true);
    let parent = tempfile::tempdir().unwrap();
    let mut setup = setup(parent.path().to_owned(), source.plan.clone());
    begin(&mut setup);
    source.entered.recv_timeout(Duration::from_secs(5)).unwrap();
    let stage = fs::read_dir(parent.path())
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    fs::write(stage.join("user.txt"), b"not ours").unwrap();
    source.release.send(()).unwrap();
    retired(&mut setup);
    assert_eq!(setup.status, Status::Failed);
    assert!(!parent.path().join(DIRECTORY).exists());
    assert_eq!(fs::read(stage.join("user.txt")).unwrap(), b"not ours");
    assert_eq!(fs::read_dir(stage).unwrap().count(), 1);
}

#[test]
fn production_policy_refuses_http_credentials_and_foreign_redirect_hosts() {
    for url in [
        "http://huggingface.co/a",
        "https://user:secret@huggingface.co/a",
        "https://huggingface.co.evil.invalid/a",
        "https://127.0.0.1/a",
        "https://huggingface.co:444/a",
    ] {
        assert!(http::Url::parse(url, &Plan::default()).is_err());
    }
}

#[test]
fn late_publication_survives_cancel_and_same_path_reselection_blocks_adoption() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for mode in 0..3 {
        let source = Source::new(false);
        let parent = tempfile::tempdir().unwrap();
        let old_model = parent.path().join("old-model.bin");
        let old_vad = parent.path().join("old-vad.bin");
        fs::write(&old_model, b"existing manual selection").unwrap();
        fs::write(&old_vad, b"existing manual VAD").unwrap();
        let ctx = egui::Context::default();
        let mut app =
            EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
        assert!(super::super::configure(
            &mut app,
            old_model.clone(),
            old_vad.clone()
        ));
        app.transcription_review.open = true;
        let review = &mut app.transcription_review;
        review.download = setup(parent.path().to_owned(), source.plan.clone());
        assert!(review.download.start(
            backend::ModelProfile::SmallQ8,
            Arc::clone(&review.model_owner),
            Arc::clone(&review.repaint)
        ));
        until(|| {
            app.transcription_review
                .download
                .job
                .as_ref()
                .unwrap()
                .handle
                .is_finished()
        });
        match mode {
            0 => {
                assert!(super::super::configure(
                    &mut app,
                    old_model.clone(),
                    old_vad.clone()
                ));
            }
            1 => app.transcription_review.download.cancel(),
            _ => app.transcription_review.open = false,
        }
        update(&mut app, &ctx);
        assert_eq!(app.transcription_review.model.as_ref(), Some(&old_model));
        assert_eq!(app.transcription_review.vad.as_ref(), Some(&old_vad));
        assert_eq!(
            app.transcription_review.download.status,
            Status::Saved,
            "{:?}",
            app.transcription_review.download.error
        );
        assert!(parent.path().join(DIRECTORY).join(MODEL_NAME).is_file());
        assert!(app.transcription_review.worker.is_none());
    }
}

#[test]
fn actual_setup_controls_require_explicit_download_and_preserve_project_and_settings() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let source = Source::new(false);
    let parent = tempfile::tempdir().unwrap();
    let settings_path = parent.path().join("settings.json");
    let settings = crate::settings::Settings {
        language: Some(ct_i18n::Language::English),
        ..Default::default()
    };
    settings.save_to(&settings_path).unwrap();
    let saved = fs::read(&settings_path).unwrap();
    let selected = parent.path().to_owned();
    let mut initial_setup = Setup::default();
    initial_setup.plan = source.plan.clone();
    initial_setup.picker = Some(Box::new(move || Some(selected.clone())));
    let mut initial = Some(initial_setup);
    let mut h = Harness::builder()
        .with_size(egui::vec2(1200.0, 1000.0))
        .build_ui_state(
            move |ui, state: &mut Option<EditorApp>| {
                let app = state.get_or_insert_with(|| {
                    let mut app = EditorApp::new_without_playback(
                        ui.ctx(),
                        settings.clone(),
                        Some(settings_path.clone()),
                        None,
                    );
                    app.transcription_review.open = true;
                    app.transcription_review.download = initial.take().unwrap();
                    app
                });
                crate::transcription_review::show_window(app, ui.ctx());
            },
            None,
        );
    h.run_steps(3);
    let app = h.state().as_ref().unwrap();
    let (project, undo, revision, settings) = (
        app.root_project().clone(),
        app.doc.editor.undo_id(),
        app.doc.editor.revision(),
        app.settings.clone(),
    );
    let click = |h: &mut Harness<'_, Option<EditorApp>>, key: &str| {
        h.get_by_role_and_label(Role::Button, &ct_i18n::tr(key))
            .scroll_to_me();
        h.run_steps(3);
        h.get_by_role_and_label(Role::Button, &ct_i18n::tr(key))
            .click();
        h.run_steps(3);
    };
    click(&mut h, "cap-model-download-open");
    click(&mut h, "cap-model-download-choose");
    assert_eq!(
        h.state()
            .as_ref()
            .unwrap()
            .transcription_review
            .download
            .parent,
        Some(parent.path().to_owned()),
        "initial destination action"
    );
    assert_eq!(source.requests.load(Ordering::SeqCst), 0);
    assert!(
        h.state()
            .as_ref()
            .unwrap()
            .transcription_review
            .runtime
            .is_none()
    );
    click(&mut h, "cap-model-download-start");
    let setup = &h.state().as_ref().unwrap().transcription_review.download;
    assert!(
        setup.busy() || setup.status == Status::Selected,
        "initial start: {:?}, {:?}",
        setup.status,
        setup.error
    );
    until(|| {
        h.run_steps(1);
        let setup = &h.state().as_ref().unwrap().transcription_review.download;
        assert_ne!(setup.status, Status::Failed, "{:?}", setup.error);
        assert_ne!(
            setup.status,
            Status::Saved,
            "completed without expected adoption"
        );
        h.state()
            .as_ref()
            .unwrap()
            .transcription_review
            .download
            .status
            == Status::Selected
    });
    let app = h.state().as_ref().unwrap();
    assert_eq!(app.root_project(), &project);
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert_eq!(app.doc.editor.revision(), revision);
    assert_eq!(app.settings, settings);
    assert_eq!(
        app.transcription_review.model.as_ref().unwrap(),
        &parent
            .path()
            .canonicalize()
            .unwrap()
            .join(DIRECTORY)
            .join(MODEL_NAME)
    );
    assert!(app.transcription_review.worker.is_none());
    assert!(app.transcription_review.active.is_none());
    assert_eq!(source.requests.load(Ordering::SeqCst), 2);
    let selected_models = (
        app.transcription_review.model.clone(),
        app.transcription_review.vad.clone(),
    );
    for close in ["cap-model-download-cancel", "cap-model-download-close"] {
        let held = Source::new(true);
        let fresh = tempfile::tempdir().unwrap();
        let target = fresh.path().to_owned();
        let mut next_setup = Setup::default();
        next_setup.plan = held.plan.clone();
        next_setup.picker = Some(Box::new(move || Some(target.clone())));
        h.state_mut()
            .as_mut()
            .unwrap()
            .transcription_review
            .download = next_setup;
        h.run_steps(3);
        click(&mut h, "cap-model-download-open");
        click(&mut h, "cap-model-download-choose");
        assert_eq!(
            h.state()
                .as_ref()
                .unwrap()
                .transcription_review
                .download
                .parent,
            Some(fresh.path().to_owned()),
            "the actual destination button must use the fresh picker"
        );
        click(&mut h, "cap-model-download-start");
        let setup = &h.state().as_ref().unwrap().transcription_review.download;
        assert!(
            setup.busy(),
            "status {:?}, error {:?}",
            setup.status,
            setup.error
        );
        held.entered.recv_timeout(Duration::from_secs(5)).unwrap();
        click(&mut h, close);
        assert!(
            h.state()
                .as_ref()
                .unwrap()
                .transcription_review
                .download
                .busy()
        );
        if close == "cap-model-download-cancel" {
            assert!(
                h.get_by_role_and_label(Role::Button, &ct_i18n::tr("cap-model-download-start"))
                    .accesskit_node()
                    .is_disabled()
            );
        }
        held.release.send(()).unwrap();
        until(|| {
            h.run_steps(1);
            !h.state()
                .as_ref()
                .unwrap()
                .transcription_review
                .download
                .busy()
        });
        let review = &h.state().as_ref().unwrap().transcription_review;
        assert_eq!(review.download.status, Status::Cancelled);
        assert_eq!((review.model.clone(), review.vad.clone()), selected_models);
        assert_eq!(fs::read_dir(fresh.path()).unwrap().count(), 0);
    }
    drop(h);
    assert_eq!(
        fs::read(parent.path().join("settings.json")).unwrap(),
        saved
    );
}
