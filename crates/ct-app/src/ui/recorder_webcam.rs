//! The webcam row of the recorder dialog: camera and resolution, and a live preview
//! while the webcam is switched on. The previewing camera is handed over to the
//! recording, so it does not have to start again.

use crate::ui::widgets::ComboBoxExt as _;
use std::time::Duration;

use crate::preferences::camera_display_name;

use ct_capture::webcam::{cameras, resolutions};
use ct_capture::{
    CameraDevice, CameraMode, CameraResolution, CameraState, Webcam, WebcamError, WebcamSettings,
};
use ct_i18n::tr;
use egui::{
    Color32, ColorImage, ComboBox, RichText, Sense, StrokeKind, TextureHandle, TextureOptions, Ui,
    vec2,
};
use egui_phosphor::regular as icon;

/// Size of the preview in the dialog (points).
const PREVIEW_SIZE: [f32; 2] = [192.0, 108.0];
/// Width of the preview picture in pixels (sharp at 2× display scaling).
const PREVIEW_PIXELS: u32 = 384;
/// Repaint interval while the preview runs.
const PREVIEW_REPAINT: Duration = Duration::from_millis(33);
/// Resolutions offered before the camera has told which ones it has.
const COMMON_SIZES: [(u32, u32); 2] = [(1280, 720), (1920, 1080)];

pub struct WebcamSetup {
    cameras: Vec<CameraDevice>,
    pub enabled: bool,
    /// The chosen camera's id.
    device: Option<String>,
    resolution: CameraResolution,
    /// Runs while the webcam is on and the dialog is open.
    preview: Option<Webcam>,
    /// Camera and resolution the preview was opened with.
    preview_for: Option<(String, CameraResolution)>,
    texture: Option<TextureHandle>,
    /// Sequence number of the picture in `texture`.
    shown: u64,
    saved_device_missing: bool,
}

impl WebcamSetup {
    pub fn new() -> Self {
        Self::new_with_defaults(&Default::default())
    }

    pub fn new_with_defaults(defaults: &crate::settings::RecordingDefaults) -> Self {
        Self::from_devices(defaults, cameras())
    }

    pub fn from_devices(
        defaults: &crate::settings::RecordingDefaults,
        cameras: Vec<CameraDevice>,
    ) -> Self {
        use crate::settings::{CameraSize, preferences::resolve_device};
        let device = resolve_device(
            defaults.camera_id.as_deref(),
            &cameras
                .iter()
                .map(|camera| camera.id.clone())
                .collect::<Vec<_>>(),
        );
        let saved_device_missing =
            defaults.camera && defaults.camera_id.is_some() && device.is_none();
        Self {
            enabled: defaults.camera && device.is_some(),
            device,
            cameras,
            resolution: match defaults.camera_size {
                CameraSize::Automatic => CameraResolution::Automatic,
                CameraSize::DeviceDefault => CameraResolution::Default,
                CameraSize::Size { width, height } => CameraResolution::Size { width, height },
            },
            preview: None,
            preview_for: None,
            texture: None,
            shown: 0,
            saved_device_missing,
        }
    }

    pub fn has_cameras(&self) -> bool {
        !self.cameras.is_empty()
    }

    pub(super) fn needs_device(&self) -> bool {
        self.enabled && self.device.is_none()
    }

    /// What the recording needs to know, when the webcam is on.
    pub fn settings(&self) -> Option<WebcamSettings> {
        let device = self.device.clone().filter(|_| self.enabled)?;
        Some(WebcamSettings {
            device,
            resolution: self.resolution,
        })
    }

    /// The running preview camera, for the recording to take over. A camera that failed
    /// is not handed over: the recording tries to open it once more (it may have been
    /// busy only for a moment).
    pub fn take_camera(&mut self) -> Option<Webcam> {
        self.preview_for = None;
        self.preview
            .take()
            .filter(|camera| !matches!(camera.state(), CameraState::Failed(_)))
    }

    /// Opens, re-opens or closes the preview to match the choices.
    fn sync_preview(&mut self, open: &mut impl FnMut(&str, CameraResolution) -> Webcam) {
        let wanted = self
            .settings()
            .map(|settings| (settings.device, settings.resolution));
        if wanted == self.preview_for {
            return;
        }
        // Keep UI responsive; the native worker gate admits another mode of this
        // device only after its previous source has finished cleanup.
        if let Some(preview) = self.preview.take() {
            preview.stop_without_waiting();
        }
        self.texture = None;
        self.shown = 0;
        self.preview = wanted
            .as_ref()
            .map(|(device, resolution)| open(device, *resolution));
        self.preview_for = wanted;
    }

    fn camera_name(&self) -> String {
        self.device
            .as_ref()
            .and_then(|id| self.cameras.iter().enumerate().find(|(_, c)| c.id == *id))
            .map(|(index, c)| camera_display_name(&c.id, &c.name, index).into_owned())
            .unwrap_or_else(|| tr("recorder-choose-device"))
    }

    /// The modes the open camera offers (empty while it opens or when it failed).
    fn modes(&self) -> Vec<CameraMode> {
        match self.preview.as_ref().map(Webcam::state) {
            Some(CameraState::Running { modes, .. }) => resolutions(&modes),
            _ => Vec::new(),
        }
    }

    /// The webcam cell of the recorder dialog's grid.
    pub fn show(&mut self, ui: &mut Ui) {
        self.show_with_opener(ui, &mut Webcam::open);
    }

    fn show_with_opener(
        &mut self,
        ui: &mut Ui,
        open: &mut impl FnMut(&str, CameraResolution) -> Webcam,
    ) {
        crate::ui::direction::vertical(ui, |ui| {
            ui.horizontal(|ui| {
                let has_cameras = self.has_cameras();
                let toggle = ui.add_enabled(
                    has_cameras,
                    egui::Checkbox::new(
                        &mut self.enabled,
                        format!("{}  {}", icon::WEBCAM, tr("recorder-webcam")),
                    ),
                );
                if toggle.changed() {
                    self.saved_device_missing = false;
                }
                if !self.enabled && self.saved_device_missing && self.device.is_none() {
                    ui.label(
                        RichText::new(tr("recorder-saved-device-unavailable"))
                            .small()
                            .weak(),
                    );
                    return;
                }
                if !has_cameras {
                    ui.label(RichText::new(tr("recorder-no-camera")).small().weak());
                    return;
                }
                if self.device.is_none() && !self.enabled {
                    return;
                }
                ui.add_enabled_ui(self.enabled, |ui| {
                    let name = self.camera_name();
                    let picker = ComboBox::from_id_salt("rec_camera")
                        .width(220.0)
                        .truncate()
                        .selected_text(&name)
                        .show_choices(ui, |ui| {
                            for (index, camera) in self.cameras.iter().enumerate() {
                                ui.selectable_value(
                                    &mut self.device,
                                    Some(camera.id.clone()),
                                    camera_display_name(&camera.id, &camera.name, index).as_ref(),
                                );
                            }
                        });
                    crate::ui::widgets::accessible_name(&picker.response, &name);
                });
            });
            if !self.enabled || self.needs_device() {
                self.sync_preview(open);
                return;
            }
            ui.horizontal(|ui| {
                ui.label(tr("recorder-webcam-resolution"));
                self.resolution_picker(ui);
            });
            self.sync_preview(open);
            self.preview_picture(ui);
        });
    }

    fn resolution_picker(&mut self, ui: &mut Ui) {
        let label = |resolution: CameraResolution, fps: Option<u32>| match (resolution, fps) {
            (CameraResolution::Automatic, _) => tr("recorder-webcam-automatic"),
            (CameraResolution::Default, _) => tr("recorder-webcam-default"),
            (CameraResolution::Size { width, height }, Some(fps)) => {
                format!("{width} × {height}  ({fps} fps)")
            }
            (CameraResolution::Size { width, height }, None) => format!("{width} × {height}"),
        };
        let modes = self.modes();
        let mut options: Vec<(CameraResolution, Option<u32>)> = vec![
            (CameraResolution::Automatic, None),
            (CameraResolution::Default, None),
        ];
        if modes.is_empty() {
            options.extend(
                COMMON_SIZES
                    .map(|(width, height)| (CameraResolution::Size { width, height }, None)),
            );
        } else {
            options.extend(modes.iter().map(|m| {
                (
                    CameraResolution::Size {
                        width: m.width,
                        height: m.height,
                    },
                    Some(m.rate.nominal_fps()),
                )
            }));
        }
        if !options.iter().any(|(r, _)| *r == self.resolution) {
            options.push((self.resolution, None));
        }
        let selected = options
            .iter()
            .find(|(r, _)| *r == self.resolution)
            .map(|(r, fps)| label(*r, *fps))
            .unwrap_or_default();
        ComboBox::from_id_salt("rec_camera_resolution")
            .width(180.0)
            .selected_text(selected)
            .show_choices(ui, |ui| {
                for (resolution, fps) in options {
                    ui.selectable_value(&mut self.resolution, resolution, label(resolution, fps));
                }
            });
    }

    /// The latest camera picture, or what the camera is doing instead.
    fn preview_picture(&mut self, ui: &mut Ui) {
        let Some(camera) = &self.preview else {
            return;
        };
        ui.ctx().request_repaint_after(PREVIEW_REPAINT);
        if let Some(frame) = camera.latest()
            && frame.sequence != self.shown
        {
            let (size, rgba) = frame.thumbnail_rgba(PREVIEW_PIXELS);
            let image = ColorImage::from_rgba_unmultiplied(size, &rgba);
            match &mut self.texture {
                Some(texture) => texture.set(image, TextureOptions::LINEAR),
                None => {
                    self.texture = Some(ui.ctx().load_texture(
                        "webcam-preview",
                        image,
                        TextureOptions::LINEAR,
                    ));
                }
            }
            self.shown = frame.sequence;
        }
        let (rect, _) = ui.allocate_exact_size(PREVIEW_SIZE.into(), Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(rect, 6, Color32::from_gray(24));
        match (&self.texture, camera.state()) {
            (Some(texture), state) if !matches!(state, CameraState::Failed(_)) => {
                // Letterboxed into the preview area.
                let [w, h] = texture.size().map(|v| v.max(1) as f32);
                let scale = (rect.width() / w).min(rect.height() / h);
                let shown = egui::Rect::from_center_size(rect.center(), vec2(w, h) * scale);
                painter.image(
                    texture.id(),
                    shown,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            (_, state) => {
                let text = match state {
                    CameraState::Failed(error) => {
                        ct_i18n::tr!("recorder-webcam-error", error = webcam_error_text(&error))
                    }
                    _ => tr("recorder-webcam-starting"),
                };
                let galley = painter.layout(
                    text,
                    egui::FontId::proportional(11.0),
                    Color32::from_gray(200),
                    rect.width() - 16.0,
                );
                painter.galley(
                    rect.center() - galley.size() / 2.0,
                    galley,
                    Color32::from_gray(200),
                );
            }
        }
        painter.rect_stroke(
            rect,
            6,
            egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
            StrokeKind::Inside,
        );
    }
}

impl Drop for WebcamSetup {
    fn drop(&mut self) {
        // The shared native camera path orders a new open behind this source's
        // cleanup. A preview transferred with take_camera is no longer ours.
        if let Some(preview) = self.preview.take() {
            preview.stop_without_waiting();
        }
    }
}

impl Default for WebcamSetup {
    fn default() -> Self {
        Self::new()
    }
}

/// Why a camera or its recording stopped, in the user's language. What the system or
/// the encoder reported is passed on as it is.
pub fn webcam_error_text(error: &WebcamError) -> String {
    match (webcam_error_id(error), error) {
        (Some(id), _) => tr(id),
        (None, WebcamError::Device(text) | WebcamError::Encoder(text)) => text.clone(),
        (None, other) => other.to_string(),
    }
}

/// The message for a failure the program words itself; `None` for what the system or
/// the encoder reported.
fn webcam_error_id(error: &WebcamError) -> Option<&'static str> {
    Some(match error {
        WebcamError::NotFound => "webcam-error-not-found",
        WebcamError::Disconnected => "webcam-error-disconnected",
        WebcamError::NoPicture => "webcam-error-no-picture",
        WebcamError::Stopped => "webcam-error-stopped",
        WebcamError::Unsupported => "webcam-error-unsupported",
        WebcamError::Faulty => "webcam-error-faulty",
        // The details are for the log.
        WebcamError::Unavailable(_) => "webcam-error-unavailable",
        WebcamError::EncoderStopped => "webcam-error-encoder-stopped",
        WebcamError::Device(_) | WebcamError::Encoder(_) => return None,
    })
}

#[cfg(test)]
mod setup_cancel_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use ct_capture::CameraFrame;
    use ct_capture::webcam::{CameraFormat, FrameSource};
    use ct_model::FrameRate;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use std::sync::Arc;
    use std::time::Instant;

    /// A camera showing color bars at 30 fps, with two modes.
    struct Bars;

    impl FrameSource for Bars {
        fn mode(&self) -> CameraMode {
            self.modes()[0]
        }

        fn modes(&self) -> Vec<CameraMode> {
            [(640, 360), (1280, 720)]
                .map(|(width, height)| CameraMode {
                    width,
                    height,
                    rate: FrameRate::FPS_30,
                    format: CameraFormat::Yuy2,
                })
                .to_vec()
        }

        fn next_frame(&mut self) -> Result<Option<CameraFrame>, WebcamError> {
            std::thread::sleep(Duration::from_millis(33));
            let colors: [[u8; 4]; 4] = [
                [40, 40, 220, 255],
                [40, 200, 40, 255],
                [220, 60, 40, 255],
                [230, 230, 230, 255],
            ];
            let bgra = (0..360)
                .flat_map(|_| (0..640).flat_map(|x| colors[x * 4 / 640]))
                .collect();
            Ok(Some(CameraFrame {
                bgra: Arc::new(bgra),
                width: 640,
                height: 360,
                captured: Instant::now(),
                sequence: 0,
            }))
        }
    }

    #[test]
    fn missing_saved_webcam_is_quiet_until_explicitly_requested() {
        const MISSING: &str = "unavailable-camera-symbolic-link";
        const AVAILABLE: &str = "enumerated-camera-symbolic-link";
        let mut saved = crate::settings::RecordingDefaults {
            camera: true,
            camera_id: Some(MISSING.into()),
            ..Default::default()
        };
        let cameras = vec![CameraDevice {
            id: AVAILABLE.into(),
            name: AVAILABLE.into(),
        }];
        let setup = WebcamSetup::from_devices(&saved, cameras.clone());
        let mut h = Harness::builder()
            .with_size(vec2(540.0, 300.0))
            .build_ui_state(
                |ui, setup: &mut WebcamSetup| {
                    setup.show_with_opener(ui, &mut |_, _| panic!("unexpected camera open"));
                },
                setup,
            );
        let label = format!("{}  {}", icon::WEBCAM, tr("recorder-webcam"));
        let unavailable = tr("recorder-saved-device-unavailable");
        h.run();
        assert!(h.query_by_label(&unavailable).is_some());
        assert!(h.query_by_label(MISSING).is_none());
        assert!(h.state().settings().is_none());
        assert!(!h.state().needs_device());

        let role = egui::accesskit::Role::CheckBox;
        h.get_by_role_and_label(role, &label).click();
        h.run();
        assert!(h.query_by_label(&unavailable).is_none());
        assert!(h.query_by_label(&tr("recorder-choose-device")).is_some());
        assert!(h.state().settings().is_none());
        assert!(h.state().needs_device());

        h.get_by_role_and_label(role, &label).click();
        h.run();
        assert!(h.query_by_label(&unavailable).is_none());
        assert!(!h.state().needs_device());
        assert_eq!(saved.camera_id.as_deref(), Some(MISSING));

        saved.camera = false;
        *h.state_mut() = WebcamSetup::from_devices(&saved, cameras);
        h.run();
        assert!(h.query_by_label(&unavailable).is_none());
        assert_eq!(
            camera_display_name(AVAILABLE, AVAILABLE, 0),
            format!("{} 1", tr("recorder-webcam")),
        );
        assert_eq!(
            camera_display_name(AVAILABLE, "Friendly camera", 0),
            "Friendly camera"
        );
    }

    fn with_bars() -> WebcamSetup {
        // The labels are looked up in English, as in the other tests.
        ct_i18n::set_language(ct_i18n::Language::English);
        let device = "test-bars".to_owned();
        WebcamSetup {
            cameras: vec![CameraDevice {
                id: device.clone(),
                name: "Test bars".into(),
            }],
            enabled: true,
            device: Some(device.clone()),
            resolution: CameraResolution::Automatic,
            preview: Some(Webcam::from_source(|| {
                Ok(Box::new(Bars) as Box<dyn FrameSource>)
            })),
            preview_for: Some((device, CameraResolution::Automatic)),
            texture: None,
            shown: 0,
            saved_device_missing: false,
        }
    }

    fn run_until(harness: &mut Harness<'_, WebcamSetup>, done: impl Fn(&WebcamSetup) -> bool) {
        let start = Instant::now();
        while !done(harness.state()) {
            assert!(start.elapsed() < Duration::from_secs(5), "timed out");
            harness.step();
            std::thread::sleep(Duration::from_millis(10));
        }
        harness.step();
    }

    #[test]
    fn the_preview_shows_the_camera_and_offers_its_resolutions() {
        let mut harness = Harness::builder()
            .with_size(vec2(520.0, 240.0))
            .with_pixels_per_point(1.0)
            .wgpu()
            .build_ui_state(|ui, setup: &mut WebcamSetup| setup.show(ui), with_bars());
        run_until(&mut harness, |s| s.texture.is_some());
        // Full HD (or the nearest the camera has) unless asked otherwise.
        assert_eq!(
            harness.state().settings(),
            Some(WebcamSettings {
                device: "test-bars".into(),
                resolution: CameraResolution::Automatic
            })
        );
        harness.get_by_value("Automatic (up to Full HD)").click();
        harness.step();
        harness.step();
        // The camera's own setting, and its sizes with their rates, largest first.
        harness.get_by_label("Camera default");
        harness.get_by_label("1280 × 720  (30 fps)");
        harness.get_by_label("640 × 360  (30 fps)");
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-screens");
        std::fs::create_dir_all(&dir).unwrap();
        match harness.render() {
            Ok(image) => image
                .save(dir.join("44-recorder-webcam-preview.png"))
                .unwrap(),
            Err(err) => eprintln!("skipping screenshot: {err}"),
        }

        // Switching the webcam off releases the camera.
        harness.state_mut().enabled = false;
        harness.step();
        assert!(harness.state().preview.is_none() && harness.state().settings().is_none());
        assert!(harness.state_mut().take_camera().is_none());
    }

    #[test]
    fn a_camera_that_cannot_start_says_why() {
        let mut setup = with_bars();
        setup.preview = Some(Webcam::from_source(|| {
            Err(WebcamError::Device("in use by another program".into()))
        }));
        let mut harness = Harness::builder()
            .with_size(vec2(520.0, 240.0))
            .build_ui_state(|ui, setup: &mut WebcamSetup| setup.show(ui), setup);
        run_until(&mut harness, |s| {
            matches!(
                s.preview.as_ref().map(Webcam::state),
                Some(CameraState::Failed(_))
            )
        });
        // Without a mode list the common sizes are offered.
        harness.get_by_value("Automatic (up to Full HD)").click();
        harness.step();
        harness.step();
        harness.get_by_label("1920 × 1080");
        // The recording does not take a failed camera over: it opens the camera anew
        // from its settings (and reports a failure itself).
        let state = harness.state_mut();
        assert!(state.take_camera().is_none());
        assert!(state.settings().is_some());
    }

    #[test]
    fn expected_webcam_failures_are_worded_in_every_language() {
        use ct_i18n::{Language, Translator};
        for language in [Language::English, Language::German, Language::Russian] {
            let t = Translator::new(language);
            for error in [
                WebcamError::NotFound,
                WebcamError::Disconnected,
                WebcamError::NoPicture,
                WebcamError::Stopped,
                WebcamError::Unsupported,
                WebcamError::Faulty,
                WebcamError::Unavailable("mfplat.dll is not available".into()),
                WebcamError::EncoderStopped,
            ] {
                let id = webcam_error_id(&error).expect("worded by the program");
                let text = t.format(id, None);
                assert!(!text.is_empty() && text != id, "{language:?} {id}");
                // Not the program's own English wording of the error.
                if language != Language::English {
                    assert_ne!(text, error.to_string(), "{language:?} {id}");
                }
            }
        }
        // The bar's hover while recording does not call the screen recording complete
        // (as the message after the recording does).
        let de = Translator::new(Language::German);
        assert!(
            !de.format("recorder-webcam-stopped-live", None)
                .contains("vollständig")
        );
        assert!(
            de.format("recorder-webcam-failed", None)
                .contains("vollständig")
        );
        // What the system or the encoder says is passed on.
        let busy = WebcamError::Device("Zugriff verweigert".into());
        assert_eq!(webcam_error_text(&busy), "Zugriff verweigert");
        // The program's own details stay in the log.
        let missing = WebcamError::Unavailable("mfplat.dll is not available".into());
        assert!(!webcam_error_text(&missing).contains("mfplat"));
    }
}
