use super::*;
use crate::settings::{RecordingDefaults, Settings};
use crate::ui::recorder::{RecorderDialog, show_dialog};
use ct_capture::CameraFrame;
use ct_capture::webcam::{CameraFormat, FrameSource};
use ct_model::FrameRate;
use std::thread::ThreadId;

// The existing camera Drop waits up to one second. This shorter deadline is a
// declared bounded responsiveness oracle, not a timing-free native guarantee.
pub(super) const WATCHDOG: Duration = Duration::from_millis(500);
pub(super) const CLEANUP_WAIT: Duration = Duration::from_secs(5);

pub(super) struct Release {
    first: Option<mpsc::Sender<()>>,
    last: Option<mpsc::Sender<()>>,
}

impl Release {
    pub fn first(&mut self) {
        if let Some(sender) = self.first.take() {
            let _ = sender.send(());
        }
    }
}

impl Drop for Release {
    fn drop(&mut self) {
        self.first();
        if let Some(sender) = self.last.take() {
            let _ = sender.send(());
        }
    }
}

struct HeldSource {
    entered: Option<mpsc::Sender<ThreadId>>,
    continued: Option<mpsc::Sender<()>>,
    first: mpsc::Receiver<()>,
    last: mpsc::Receiver<()>,
    released: mpsc::Sender<(ThreadId, ThreadId)>,
    opened_on: ThreadId,
    drops: Arc<AtomicUsize>,
}

impl FrameSource for HeldSource {
    fn mode(&self) -> CameraMode {
        CameraMode {
            width: 2,
            height: 2,
            rate: FrameRate::FPS_30,
            format: CameraFormat::Rgb,
        }
    }

    fn next_frame(&mut self) -> Result<Option<CameraFrame>, WebcamError> {
        if let Some(entered) = self.entered.take() {
            let _ = entered.send(std::thread::current().id());
            let _ = self.first.recv_timeout(Duration::from_secs(12));
            Ok(None)
        } else {
            if let Some(continued) = self.continued.take() {
                let _ = continued.send(());
            }
            let _ = self.last.recv_timeout(Duration::from_secs(12));
            Err(WebcamError::Stopped)
        }
    }
}

impl Drop for HeldSource {
    fn drop(&mut self) {
        self.drops.fetch_add(1, Ordering::SeqCst);
        let _ = self
            .released
            .send((self.opened_on, std::thread::current().id()));
    }
}

pub(super) struct Held {
    pub setup: WebcamSetup,
    pub entered: mpsc::Receiver<ThreadId>,
    pub continued: mpsc::Receiver<()>,
    pub released: mpsc::Receiver<(ThreadId, ThreadId)>,
    pub drops: Arc<AtomicUsize>,
    pub release: Release,
}

pub(super) fn no_devices() -> WebcamSetup {
    let setup = WebcamSetup::from_devices(&RecordingDefaults::default(), Vec::new());
    assert!(setup.device.is_none());
    assert!(setup.settings().is_none());
    assert!(!setup.enabled);
    assert!(setup.preview_for.is_none());
    setup
}

pub(super) fn held_preview() -> Held {
    let (entered_tx, entered) = mpsc::channel();
    let (continued_tx, continued) = mpsc::channel();
    let (first_tx, first) = mpsc::channel();
    let (last_tx, last) = mpsc::channel();
    let (released_tx, released) = mpsc::channel();
    let drops = Arc::new(AtomicUsize::new(0));
    let source_drops = drops.clone();
    let camera = Webcam::from_source(move || {
        Ok(Box::new(HeldSource {
            entered: Some(entered_tx),
            continued: Some(continued_tx),
            first,
            last,
            released: released_tx,
            opened_on: std::thread::current().id(),
            drops: source_drops,
        }) as Box<dyn FrameSource>)
    });
    let mut setup = no_devices();
    // Deliberate teardown-only state: retain a generated preview with no eligible
    // device in the catalog. Even a refresh has wanted=None, so the native open
    // closure cannot run. Selection/preview eligibility is outside this test.
    setup.preview = Some(camera);
    Held {
        setup,
        entered,
        continued,
        released,
        drops,
        release: Release {
            first: Some(first_tx),
            last: Some(last_tx),
        },
    }
}

pub(super) struct Ui {
    app: Option<EditorApp>,
    setup: Option<WebcamSetup>,
}

pub(super) type UiHarness = Harness<'static, Ui>;

pub(super) fn app(h: &UiHarness) -> &EditorApp {
    h.state().app.as_ref().unwrap()
}

pub(super) fn harness(setup: WebcamSetup) -> UiHarness {
    Harness::builder()
        .with_size(vec2(960.0, 840.0))
        .build_ui_state(
            |ui, state: &mut Ui| {
                let app = state.app.get_or_insert_with(|| {
                    let mut app = EditorApp::new_with_audio(
                        ui.ctx(),
                        Settings {
                            language: Some(ct_i18n::Language::English),
                            ..Default::default()
                        },
                        None,
                        None,
                        || None,
                    );
                    app.state.recorder_dialog = Some(RecorderDialog::from_devices(
                        &RecordingDefaults::default(),
                        Vec::new(),
                        Vec::new(),
                        Vec::new(),
                        state
                            .setup
                            .take()
                            .expect("one prepared setup; never enumerate as fallback"),
                    ));
                    app
                });
                // Execute only the real modal dispatcher, not unrelated editor services.
                show_dialog(ui.ctx(), app);
            },
            Ui {
                app: None,
                setup: Some(setup),
            },
        )
}

pub(super) fn assert_unchanged(h: &UiHarness, project: &ct_model::Project, settings: &Settings) {
    let app = app(h);
    assert_eq!(app.root_project(), project);
    assert_eq!(&app.settings, settings);
    assert!(!app.doc.is_dirty());
    assert!(!app.doc.editor.can_undo());
    assert!(app.media.entries().is_empty());
    assert!(app.recording.is_none());
    assert!(app.recording_registry().is_none());
    assert!(app.window_handle.is_none());
}
