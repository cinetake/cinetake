use super::super::*;
use egui_kittest::{Harness, kittest::Queryable};

pub(super) struct Ui {
    pub h: Harness<'static, Option<EditorApp>>,
    pub calls: Arc<AtomicUsize>,
    project: ct_model::Project,
    settings: crate::settings::Settings,
    commands: Vec<ViewportCommand>,
}

impl Ui {
    pub fn new(mut camera: Option<Webcam>, has_starter: bool) -> Self {
        let calls = Arc::new(AtomicUsize::new(0));
        let invoked = calls.clone();
        let mut opener: Option<window_start::Starter> = Some(Box::new(move |_, _, _| {
            invoked.fetch_add(1, Ordering::SeqCst);
            Err(RecorderError::NoFrames)
        }));
        let h = Harness::builder()
            .with_size(egui::vec2(736.0, 196.0))
            .build_ui_state(
                move |ui, state: &mut Option<EditorApp>| {
                    let app = state.get_or_insert_with(|| {
                        let mut app = super::super::fixture::app_for_context(
                            ui.ctx(),
                            Instant::now() + Duration::from_secs(3600),
                            opener.take().expect("one original countdown opener"),
                        );
                        let session = app.recording.as_mut().unwrap();
                        let Phase::Countdown {
                            camera: preview,
                            starter,
                            ..
                        } = &mut session.phase
                        else {
                            unreachable!();
                        };
                        *preview = camera.take();
                        if !has_starter {
                            *starter = None;
                        }
                        session.restore.window = Some((
                            egui::Rect::from_min_size(egui::pos2(10.0, 20.0), vec2(820.0, 640.0)),
                            egui::Rect::from_min_size(egui::pos2(12.0, 44.0), vec2(800.0, 600.0)),
                        ));
                        app
                    });
                    // Keep ordinary editor services out of terminal test frames.
                    if app.recording.is_some() {
                        app.show(ui);
                    }
                },
                None,
            );
        let app = h.state().as_ref().unwrap();
        Self {
            project: app.root_project().clone(),
            settings: app.settings.clone(),
            commands: h.output().viewport_output[&egui::ViewportId::ROOT]
                .commands
                .clone(),
            h,
            calls,
        }
    }

    pub fn app(&self) -> &EditorApp {
        self.h.state().as_ref().unwrap()
    }

    pub fn step(&mut self) {
        self.h.step();
        self.commands.extend(
            self.h.output().viewport_output[&egui::ViewportId::ROOT]
                .commands
                .clone(),
        );
    }

    pub fn canceling_visible(&self) -> bool {
        let label = tr("recorder-start-canceling");
        self.h
            .query_by_role_and_label(egui::accesskit::Role::Label, &label)
            .is_some()
    }

    pub fn unchanged(&self) -> bool {
        let app = self.app();
        app.root_project() == &self.project
            && app.settings == self.settings
            && !app.doc.is_dirty()
            && !app.doc.editor.can_undo()
            && app.media.entries().is_empty()
            && app.state.notice.is_none()
            && app.recording_registry().is_none()
            && app.recording_checkpoint_dir.is_none()
            && app.window_handle.is_none()
    }

    pub fn has_restored(&self) -> bool {
        self.commands.iter().any(|command| {
            matches!(
                command,
                ViewportCommand::Focus
                    | ViewportCommand::Decorations(true)
                    | ViewportCommand::WindowLevel(egui::WindowLevel::Normal)
            )
        })
    }

    pub fn finish_and_assert_one_restore(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while self.app().recording.is_some() && Instant::now() < deadline {
            self.step();
            std::thread::yield_now();
        }
        assert!(
            self.app().recording.is_none(),
            "cancelled cleanup reaches a terminal state"
        );
        self.step();
        self.step();
        assert_eq!(
            self.calls.load(Ordering::SeqCst),
            0,
            "cleanup must never invoke the opener"
        );
        assert!(self.unchanged());
        assert!(!self.commands.contains(&ViewportCommand::Close));
        let restore: Vec<_> = self
            .commands
            .iter()
            .filter(|command| match command {
                ViewportCommand::WindowLevel(_)
                | ViewportCommand::Decorations(_)
                | ViewportCommand::OuterPosition(_)
                | ViewportCommand::Maximized(_)
                | ViewportCommand::Focus => true,
                ViewportCommand::InnerSize(size) => *size == vec2(800.0, 600.0),
                _ => false,
            })
            .cloned()
            .collect();
        assert_eq!(
            restore,
            vec![
                ViewportCommand::WindowLevel(egui::WindowLevel::Normal),
                ViewportCommand::Decorations(true),
                ViewportCommand::InnerSize(vec2(800.0, 600.0)),
                ViewportCommand::OuterPosition(egui::pos2(10.0, 20.0)),
                ViewportCommand::Focus,
            ],
            "exactly one ordered full editor restoration"
        );
    }

    pub fn stop_retained_preview(&mut self) {
        if let Some(session) = self.h.state_mut().as_mut().unwrap().recording.as_mut()
            && let Phase::Countdown { camera, .. } = &mut session.phase
            && let Some(camera) = camera.take()
        {
            camera.stop_without_waiting();
        }
    }
}
