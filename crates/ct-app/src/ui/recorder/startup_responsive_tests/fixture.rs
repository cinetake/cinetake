use super::*;

pub(super) fn recording_settings() -> RecordingSettings {
    RecordingSettings {
        source: CaptureSource::Monitor(1),
        fps: 30,
        microphone: None,
        system_audio: false,
        keystrokes: false,
        hardware_encoding: false,
        webcam: None,
        output: "unused-startup-fixture.mkv".into(),
    }
}

pub(super) fn app_for_context(
    ctx: &Context,
    until: Instant,
    starter: window_start::Starter,
) -> EditorApp {
    let settings = crate::settings::Settings {
        language: Some(ct_i18n::Language::English),
        ..Default::default()
    };
    let mut app = EditorApp::new_with_audio(ctx, settings, None, None, || None);
    assert!(app.recording_registry().is_none());
    assert!(app.recording_checkpoint_dir.is_none());
    assert!(app.window_handle.is_none());
    app.recording = Some(RecordingSession {
        approved_take: None,
        phase: Phase::Countdown {
            until,
            settings: recording_settings(),
            camera: None,
            starter: Some(starter),
        },
        restore: RestoreInfo {
            hotkeys: None,
            pause_binding: None,
            stop_binding: None,
            marker_binding: None,
            window: None,
            observed_window: None,
            maximized: false,
            hwnd: None,
        },
        levels: (0.0, 0.0),
        discard_armed: None,
        bar_width: 720.0,
        bar_height: BAR_SIZE[1],
        palette: Default::default(),
        recording_since: None,
        markers: Default::default(),
        drawings: Default::default(),
    });
    app
}

pub(super) struct Fixture {
    ctx: Context,
    pub(super) app: EditorApp,
}

impl Fixture {
    pub(super) fn new(until: Instant, starter: window_start::Starter) -> Self {
        let ctx = Context::default();
        let app = app_for_context(&ctx, until, starter);
        ctx.run_ui(Default::default(), |_| {})
            .drop_without_applying_deltas();
        Self { ctx, app }
    }

    pub(super) fn frame(&mut self) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(720.0, 180.0),
            )),
            ..Default::default()
        };
        self.ctx
            .run_ui(input, |ui| {
                // A repeated pass after terminal failure must not enter unrelated
                // editor services. The recorder always uses the actual dispatcher.
                if self.app.recording.is_some() {
                    self.app.show(ui);
                }
            })
            .drop_without_applying_deltas();
    }
}
