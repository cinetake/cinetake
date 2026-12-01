use super::super::*;
use egui_kittest::Harness;

pub(super) type UiHarness = Harness<'static, Option<EditorApp>>;

pub(super) fn app(h: &UiHarness) -> &EditorApp {
    h.state()
        .as_ref()
        .expect("the generated UI created its app")
}

fn harness(starter: window_start::Starter) -> UiHarness {
    let mut starter = Some(starter);
    Harness::builder()
        .with_size(egui::vec2(736.0, 196.0))
        .build_ui_state(
            move |ui, state: &mut Option<EditorApp>| {
                let app = state.get_or_insert_with(|| {
                    super::super::fixture::app_for_context(
                        ui.ctx(),
                        Instant::now(),
                        starter.take().expect("one startup attempt"),
                    )
                });
                // Do not enter unrelated editor services after terminal failure.
                if app.recording.is_some() {
                    app.show(ui);
                }
            },
            None,
        )
}

pub(super) fn with_held_startup(check: impl FnOnce(&mut UiHarness)) {
    let entered = Arc::new(AtomicBool::new(false));
    let finished = Arc::new(AtomicBool::new(false));
    let calls = Arc::new(AtomicUsize::new(0));
    let work_entered = entered.clone();
    let work_finished = finished.clone();
    let work_calls = calls.clone();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (checked_tx, checked_rx) = mpsc::channel();
    let (ended_tx, ended_rx) = mpsc::channel();
    let starter: window_start::Starter = Box::new(move |settings, camera, registry| {
        struct Ended(Arc<AtomicBool>, mpsc::Sender<()>);
        impl Drop for Ended {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Release);
                let _ = self.1.send(());
            }
        }
        let _ended = Ended(work_finished, ended_tx);
        assert_eq!(settings, recording_settings());
        assert!(camera.is_none() && registry.is_none());
        work_calls.fetch_add(1, Ordering::SeqCst);
        work_entered.store(true, Ordering::Release);
        let _ = entered_tx.send(());
        release_rx
            .recv_timeout(Duration::from_secs(8))
            .expect("the controller always releases this generated attempt");
        Err(RecorderError::NoFrames)
    });
    let controller = std::thread::spawn(move || {
        let entered = entered_rx.recv_timeout(Duration::from_secs(3)).is_ok();
        let observed = entered && checked_rx.recv_timeout(Duration::from_secs(3)).is_ok();
        // Neither a failed UI assertion nor a synchronous counterprobe can strand work.
        let _ = release_tx.send(());
        (entered, observed)
    });
    let driven = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut h = harness(starter);
        let deadline = Instant::now() + Duration::from_secs(3);
        while !entered.load(Ordering::Acquire) && Instant::now() < deadline {
            h.run_steps(1);
            std::thread::yield_now();
        }
        assert!(
            entered.load(Ordering::Acquire),
            "the generated starter entered"
        );
        assert!(
            !finished.load(Ordering::Acquire),
            "the starter remains held"
        );
        h.run_steps(2);
        let project = app(&h).root_project().clone();
        let settings = app(&h).settings.clone();
        check(&mut h);
        assert!(
            !finished.load(Ordering::Acquire),
            "all control checks ran before release"
        );
        assert!(!app(&h).is_enabled(Action::NewProject));
        assert!(!app(&h).is_enabled(Action::OpenProject));
        assert!(!app(&h).is_enabled(Action::Record));
        h.state_mut()
            .as_mut()
            .unwrap()
            .request(DocumentRequest::NewProject);
        assert_eq!(app(&h).root_project(), &project);
        assert_eq!(app(&h).settings, settings);
        assert!(!app(&h).doc.is_dirty());
        assert!(!app(&h).doc.editor.can_undo());
        assert!(app(&h).media.entries().is_empty());
        assert!(app(&h).recording_registry().is_none());
        assert!(app(&h).window_handle.is_none());
        let commands = &h.output().viewport_output[&egui::ViewportId::ROOT].commands;
        assert!(!commands.contains(&ViewportCommand::Focus));
        assert!(!commands.contains(&ViewportCommand::Close));
        let _ = checked_tx.send(());
        (h, project, settings)
    }));
    // Disconnect wakes the controller immediately when a UI assertion panics.
    drop(checked_tx);
    let controlled = controller.join();
    let ended = ended_rx.recv_timeout(Duration::from_secs(5));
    let (mut h, project, settings) = match driven {
        Ok(value) => value,
        Err(panic) => std::panic::resume_unwind(panic),
    };
    let (began, observed) = controlled.expect("the release controller did not panic");
    ended.expect("generated startup work exited after release");
    assert!(
        began && observed,
        "the real controls ran while the starter was held"
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut restorations = 0;
    while app(&h).recording.is_some() && Instant::now() < deadline {
        h.run_steps(1);
        let commands = &h.output().viewport_output[&egui::ViewportId::ROOT].commands;
        restorations += commands
            .iter()
            .filter(|command| **command == ViewportCommand::Focus)
            .count();
        assert!(!commands.contains(&ViewportCommand::Close));
        std::thread::yield_now();
    }
    assert!(
        app(&h).recording.is_none(),
        "terminal startup error must settle"
    );
    assert_eq!(
        restorations, 1,
        "one terminal result restores the editor once"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(finished.load(Ordering::Acquire));
    assert_eq!(app(&h).root_project(), &project);
    assert_eq!(app(&h).settings, settings);
    assert!(!app(&h).doc.is_dirty());
    assert!(!app(&h).doc.editor.can_undo());
    assert!(app(&h).media.entries().is_empty());
    let notice = app(&h)
        .state
        .notice
        .as_ref()
        .expect("original startup failure notice");
    assert!(notice.is_error);
    assert!(notice.text.contains(&RecorderError::NoFrames.to_string()));
    for _ in 0..2 {
        h.run_steps(1);
        let commands = &h.output().viewport_output[&egui::ViewportId::ROOT].commands;
        assert!(!commands.contains(&ViewportCommand::Focus));
        assert!(!commands.contains(&ViewportCommand::Close));
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}
