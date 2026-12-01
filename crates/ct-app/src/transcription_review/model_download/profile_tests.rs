//! Held setup completion without a socket, model transfer or native inference.
use super::*;
use backend::ModelProfile::{LargeV3TurboQ8, SmallQ8};
use std::sync::mpsc;
use std::time::Instant;

fn finish(setup: &Setup) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !setup.job.as_ref().unwrap().handle.is_finished() {
        assert!(
            Instant::now() < deadline,
            "owned fixture completion did not retire"
        );
        thread::sleep(Duration::from_millis(1));
    }
}

fn held_job(owner: Arc<()>, model: PathBuf, vad: PathBuf) -> (Job, mpsc::Sender<()>) {
    let (send, receive) = mpsc::channel();
    let handle = thread::spawn(move || {
        receive.recv().unwrap();
        Ok(Pair { model, vad })
    });
    (
        Job {
            owner,
            cancel: Arc::new(AtomicBool::new(false)),
            handle,
        },
        send,
    )
}

#[test]
fn large_profile_cannot_start_the_small_only_download_even_without_ui() {
    let directory = tempfile::tempdir().unwrap();
    let mut setup = Setup::default();
    assert!(setup.parent.replace(directory.path().to_owned()).is_none());
    assert!(!setup.start(LargeV3TurboQ8, Arc::new(()), Arc::new(|| {})));
    assert!(setup.job.is_none());
    assert_eq!(setup.status, Status::Idle);
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
}

#[test]
fn late_small_completion_cannot_replace_changed_profile_or_returned_small_owner() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for final_profile in [LargeV3TurboQ8, SmallQ8] {
        let directory = tempfile::tempdir().unwrap();
        let saved = directory.path().join("saved-small.bin");
        let chosen = directory.path().join("explicit-manual.bin");
        let vad = directory.path().join("vad.bin");
        for path in [&saved, &chosen, &vad] {
            std::fs::write(path, b"owned fake worker payload").unwrap();
        }
        let ctx = egui::Context::default();
        let mut app =
            EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
        app.transcription_review.open = true;
        let before = app.root_project().clone();
        let owner = Arc::clone(&app.transcription_review.model_owner);
        let (job, release) = held_job(owner, saved.clone(), vad.clone());
        let cancelled = Arc::clone(&job.cancel);
        app.transcription_review.download.job = Some(job);
        assert!(super::super::set_profile(&mut app, LargeV3TurboQ8));
        if final_profile == SmallQ8 {
            assert!(super::super::set_profile(&mut app, SmallQ8));
        }
        assert!(cancelled.load(Ordering::Acquire));
        assert!(super::super::configure(
            &mut app,
            chosen.clone(),
            vad.clone()
        ));
        assert!(
            app.transcription_review.download.busy(),
            "old setup stays owned before Join"
        );
        release.send(()).unwrap();
        finish(&app.transcription_review.download);
        update(&mut app, &ctx);
        assert!(!app.transcription_review.download.busy());
        assert_eq!(app.transcription_review.download.status, Status::Saved);
        assert_eq!(app.transcription_review.model.as_ref(), Some(&chosen));
        assert_eq!(
            app.transcription_review.runtime.as_ref().unwrap().profile(),
            final_profile
        );
        assert_eq!(std::fs::read(saved).unwrap(), b"owned fake worker payload");
        assert_eq!(app.root_project(), &before);
        assert!(app.transcription_review.worker.is_none());
    }
}

#[test]
fn selecting_current_small_profile_preserves_setup_owner_and_adopts_its_completion() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    let model = directory.path().join("small.bin");
    let vad = directory.path().join("vad.bin");
    std::fs::write(&model, b"owned fake model").unwrap();
    std::fs::write(&vad, b"owned fake vad").unwrap();
    let ctx = egui::Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    app.transcription_review.open = true;
    let owner = Arc::clone(&app.transcription_review.model_owner);
    let (job, release) = held_job(Arc::clone(&owner), model.clone(), vad);
    let cancelled = Arc::clone(&job.cancel);
    app.transcription_review.download.job = Some(job);
    assert!(!super::super::set_profile(&mut app, SmallQ8));
    assert!(Arc::ptr_eq(&owner, &app.transcription_review.model_owner));
    assert!(!cancelled.load(Ordering::Acquire));
    release.send(()).unwrap();
    finish(&app.transcription_review.download);
    update(&mut app, &ctx);
    assert_eq!(app.transcription_review.download.status, Status::Selected);
    assert_eq!(app.transcription_review.model.as_ref(), Some(&model));
    assert_eq!(
        app.transcription_review.runtime.as_ref().unwrap().profile(),
        SmallQ8
    );
    assert!(app.transcription_review.worker.is_none());
}
