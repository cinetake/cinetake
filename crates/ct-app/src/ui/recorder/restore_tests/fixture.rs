use super::*;
use crate::app::EditorApp;
use crate::shortcuts::Target;
use std::time::{Duration, Instant};

pub(super) const NATIVE: f32 = 1.25;

pub(super) fn outer() -> Rect {
    Rect::from_min_size(pos2(-1600.0, 50.0), vec2(1020.0, 640.0))
}

pub(super) fn inner() -> Rect {
    Rect::from_min_size(pos2(-1590.0, 80.0), vec2(1000.0, 600.0))
}

fn input(zoom: f32, bar: bool) -> RawInput {
    let mut raw = RawInput::default();
    let viewport = raw.viewports.get_mut(&ViewportId::ROOT).unwrap();
    viewport.native_pixels_per_point = Some(NATIVE);
    viewport.maximized = Some(false);
    viewport.minimized = Some(false);
    viewport.fullscreen = Some(false);
    viewport.outer_rect = Some(if bar {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(430.0, 56.0))
    } else {
        outer() / (NATIVE * zoom)
    });
    viewport.inner_rect = Some(if bar {
        viewport.outer_rect.unwrap()
    } else {
        inner() / (NATIVE * zoom)
    });
    raw.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 700.0)));
    raw
}

pub(super) struct Fixture {
    ctx: Context,
    app: EditorApp,
}

impl Fixture {
    pub(super) fn begin(previous_zoom: f32, begin_zoom: f32) -> Self {
        let ctx = Context::default();
        let mut settings = crate::settings::Settings {
            language: Some(ct_i18n::Language::English),
            ..Default::default()
        };
        for target in [
            Target::RecorderPause,
            Target::RecorderStop,
            Target::RecorderMarker,
        ] {
            settings.shortcuts.set(target, None).unwrap();
        }
        let mut app = EditorApp::new_with_audio(&ctx, settings, None, None, || None);
        ctx.set_zoom_factor(previous_zoom);
        ctx.run_ui(Default::default(), |_| {})
            .drop_without_applying_deltas();
        ctx.set_zoom_factor(begin_zoom);
        let mut raw = input(previous_zoom, false);
        <EditorApp as eframe::App>::raw_input_hook(&mut app, &ctx, &mut raw);
        let output = ctx.run_ui(raw, |ui| {
            super::super::super::begin(
                ui.ctx(),
                &mut app,
                ct_capture::RecordingSettings {
                    source: ct_capture::CaptureSource::Window(202),
                    fps: 30,
                    microphone: None,
                    system_audio: false,
                    keystrokes: false,
                    hardware_encoding: false,
                    webcam: None,
                    output: "unused-restore-fixture.mkv".into(),
                },
                true,
                false,
                || None,
                |_| Ok(()),
            )
            .unwrap();
        });
        output.drop_without_applying_deltas();
        assert!(app.recording.is_some());
        Self { ctx, app }
    }

    pub(super) fn finish(
        mut self,
        operation: Operation,
        zoom: f32,
        keyboard_zoom: bool,
    ) -> (Vec<ViewportCommand>, f32) {
        let previous_zoom = self.ctx.zoom_factor();
        self.ctx.set_zoom_factor(zoom);
        let mut pending = Pending::with_work(
            operation,
            RecordedFiles {
                video: "unused-restore-fixture.mkv".into(),
                cursor: "unused-restore-fixture.ctcursor".into(),
                webcam: None,
            },
            None,
            Box::new(move || match operation {
                Operation::Stop => Completion::Stopped(Err(RecorderError::NoFrames)),
                Operation::Discard => Completion::Discarded(Ok(())),
            }),
        );
        // Readiness only: the result is queued before testing the actual UI adopter.
        // No recorder, file, capture source, hotkey or audio device is opened.
        pending.job.start_using(&self.ctx, |work| {
            let thread = std::thread::spawn(work);
            let deadline = Instant::now() + Duration::from_secs(2);
            while !thread.is_finished() {
                assert!(Instant::now() < deadline, "stand-in work must complete");
                std::thread::yield_now();
            }
            Ok(thread)
        });
        let mut session = self.app.recording.take().unwrap();
        session.phase = super::super::super::Phase::Finishing(pending);
        install(&self.ctx, &mut self.app, session);
        let mut raw = input(previous_zoom, true);
        if keyboard_zoom {
            raw.events.push(egui::Event::Key {
                key: egui::Key::Plus,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            });
        }
        <EditorApp as eframe::App>::raw_input_hook(&mut self.app, &self.ctx, &mut raw);
        let mut passes = 0;
        let mut output = self.ctx.run_ui(raw, |ui| {
            passes += 1;
            show(ui, &mut self.app);
            if keyboard_zoom && passes == 1 {
                ui.ctx()
                    .request_discard("exercise keyboard zoom after finalizer adoption");
            }
        });
        assert_eq!(passes, if keyboard_zoom { 2 } else { 1 });
        assert!(self.app.recording.is_none());
        assert!(!self.app.doc.is_dirty());
        assert!(!self.app.doc.editor.can_undo());
        let commands = output
            .viewport_output
            .remove(&ViewportId::ROOT)
            .unwrap()
            .commands;
        output.drop_without_applying_deltas();
        (commands, self.ctx.zoom_factor())
    }
}
