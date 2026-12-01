//! Real countdown dispatch with blocked generated work and no native resources.

use super::*;
use crate::{actions::Action, app::Pending as DocumentRequest};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
    mpsc,
};

#[path = "startup_responsive_tests/fixture.rs"]
mod fixture;
use fixture::{Fixture, recording_settings};

#[path = "startup_responsive_tests/controls.rs"]
mod controls;

#[path = "startup_responsive_tests/countdown.rs"]
mod countdown;

#[path = "startup_responsive_tests/hook_errors.rs"]
mod hook_errors;

#[test]
fn expired_countdown_keeps_the_actual_ui_responsive_during_startup() {
    let entered = Arc::new(AtomicBool::new(false));
    let finished = Arc::new(AtomicBool::new(false));
    let calls = Arc::new(AtomicUsize::new(0));
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (presented_tx, presented_rx) = mpsc::channel();
    let work_entered = entered.clone();
    let work_finished = finished.clone();
    let work_calls = calls.clone();
    let mut fixture = Fixture::new(
        Instant::now(),
        Box::new(move |settings, camera, registry| {
            struct Finished(Arc<AtomicBool>);
            impl Drop for Finished {
                fn drop(&mut self) {
                    self.0.store(true, Ordering::Release);
                }
            }
            let _finished = Finished(work_finished);
            assert_eq!(settings, recording_settings());
            assert!(camera.is_none());
            assert!(registry.is_none());
            work_calls.fetch_add(1, Ordering::SeqCst);
            work_entered.store(true, Ordering::Release);
            let _ = entered_tx.send(());
            release_rx
                .recv_timeout(Duration::from_secs(5))
                .expect("the controller always releases generated startup work");
            Err(RecorderError::NoFrames)
        }),
    );
    let project = fixture.app.root_project().clone();
    let settings = fixture.app.settings.clone();
    // Release on every controller path, including the synchronous baseline.
    // Correctness is frame-before-release ordering, not a latency threshold.
    let controller = std::thread::spawn(move || {
        let began = entered_rx.recv_timeout(Duration::from_secs(2)).is_ok();
        let responsive = began && presented_rx.recv_timeout(Duration::from_secs(2)).is_ok();
        let _ = release_tx.send(());
        responsive
    });
    let drive = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            fixture.frame();
            // This notification is deliberately outside run_ui: the whole UI
            // frame, including every requested repeat pass, has returned.
            if entered.load(Ordering::Acquire)
                && !finished.load(Ordering::Acquire)
                && fixture.app.recording.is_some()
            {
                assert!(!fixture.app.is_enabled(Action::NewProject));
                assert!(!fixture.app.is_enabled(Action::OpenProject));
                assert!(!fixture.app.is_enabled(Action::Record));
                fixture.app.request(DocumentRequest::NewProject);
                assert_eq!(fixture.app.root_project(), &project);
                let _ = presented_tx.send(());
                break;
            }
            if finished.load(Ordering::Acquire) && fixture.app.recording.is_none() {
                break;
            }
            std::thread::yield_now();
        }
    }));
    // Join before any assertion can unwind the fixture with held synthetic work.
    let responsive = controller
        .join()
        .expect("the release controller did not panic");
    if let Err(panic) = drive {
        std::panic::resume_unwind(panic);
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while fixture.app.recording.is_some() && Instant::now() < deadline {
        fixture.frame();
        std::thread::yield_now();
    }
    assert!(
        fixture.app.recording.is_none(),
        "startup did not settle after release"
    );
    assert!(finished.load(Ordering::Acquire));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.app.root_project(), &project);
    assert_eq!(fixture.app.settings, settings);
    assert!(!fixture.app.doc.is_dirty());
    assert!(!fixture.app.doc.editor.can_undo());
    assert!(fixture.app.media.entries().is_empty());
    let notice = fixture
        .app
        .state
        .notice
        .as_ref()
        .expect("startup failure notice");
    assert!(notice.is_error);
    assert!(notice.text.contains(&RecorderError::NoFrames.to_string()));
    assert!(
        responsive,
        "the expired countdown blocked EditorApp::show until the starter was released"
    );
}

#[test]
fn countdown_before_its_deadline_draws_without_dispatching_startup() {
    let mut fixture = Fixture::new(
        Instant::now() + Duration::from_secs(3600),
        Box::new(|_, _, _| panic!("startup must wait for the countdown deadline")),
    );
    for _ in 0..3 {
        fixture.frame();
    }
    assert!(matches!(
        fixture.app.recording.as_ref().map(|session| &session.phase),
        Some(Phase::Countdown {
            starter: Some(_),
            ..
        })
    ));
    assert!(fixture.app.state.notice.is_none());
    assert!(!fixture.app.doc.is_dirty());
    assert!(!fixture.app.doc.editor.can_undo());
}
