//! Recorder: setup dialog, countdown and the compact recording bar.
//!
//! While recording, the main window turns into a small always-on-top bar that is
//! excluded from screen capture by default; remote visibility is optional. The
//! window returns to the editor when the recording stops.

use crate::ui::direction::GridExt as _;
use crate::ui::direction::ShowMirrored as _;
use crate::ui::widgets::ComboBoxExt as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ct_capture::webcam::webcam_path;
use ct_capture::win::{self, MonitorInfo, WindowInfo};
use ct_capture::{CaptureSource, Recorder, RecorderError, RecordingSettings, Webcam};
use ct_i18n::tr;
use ct_model::Time;
use egui::{Color32, Context, Grid, Id, Layout, Modal, RichText, Ui, ViewportCommand, vec2};
use egui_phosphor::regular as icon;
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

use crate::app::EditorApp;
use crate::shortcuts::{Binding, Platform, Target};
use crate::theme::brand;
use crate::ui::recorder_webcam::{WebcamSetup, webcam_error_text};

mod bar_placement;
mod cadence;
mod drawings;
pub use drawings::DrawingControls;
#[path = "recorder/finishing.rs"]
mod finishing;
#[path = "recorder/job.rs"]
mod job;
#[path = "recorder/markers.rs"]
mod markers;
mod microphone_check;
mod microphone_check_ui;
#[cfg(test)]
mod microphone_check_ui_tests;
#[cfg(test)]
mod remote_controls_tests;
#[cfg(test)]
mod restore_cancel_tests;
pub(crate) mod restore_commands;
mod source_picker;
mod starting;
mod starting_status;
#[cfg(test)]
mod startup_responsive_tests;

#[cfg(test)]
mod preview_fixture;
pub use starting_status::{Command, starting_status_panel};
mod approved;
#[path = "recorder/window_start.rs"]
mod window_start;
use crate::automation::{protocol::RecordingState, recording::Take};
pub(crate) use approved::{begin_approved, hidden_approved_close, pause_approved, stop_approved};
pub use finishing::status_panel as finishing_status_panel;
pub(crate) use window_start::Starter as ApprovedStarter;

#[cfg(test)]
#[path = "recorder/defaults_tests.rs"]
mod defaults_tests;

#[cfg(test)]
#[path = "recorder/region_tests.rs"]
mod region_tests;

#[cfg(test)]
#[path = "recorder/palette_tests.rs"]
mod palette_tests;

#[cfg(test)]
#[path = "recorder/window_self_tests.rs"]
mod window_self_tests;

const COUNTDOWN: Duration = Duration::from_secs(3);
/// Initial size of the recording bar; it widens when its content needs more room.
const BAR_SIZE: [f32; 2] = [430.0, 56.0];
/// Search expands the same capture-excluded window, never a separate viewport.
const SEARCH_HEIGHT: f32 = 360.0;
/// Horizontal inner margin of the recording bar.
const BAR_MARGIN: i8 = 12;
const BAR_FILL: Color32 = Color32::from_rgb(0x1B, 0x1C, 0x22);
/// How long the discard button waits for the confirming second click.
const DISCARD_CONFIRM: Duration = Duration::from_secs(3);
/// Clicks on the bar right after the countdown ends are ignored: they were aimed at
/// the countdown's Cancel button, which the Stop button replaces.
const CLICK_GUARD: Duration = Duration::from_millis(400);
/// A second click this soon after the first is a double click, not a confirmation.
const DISCARD_DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// Editor size after recording when the previous size is unknown.
const FALLBACK_SIZE: [f32; 2] = [1440.0, 900.0];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    Display,
    Window,
    Region,
}

/// Region presets: (label, width, height); `None` = custom.
const REGION_PRESETS: [(&str, Option<(u32, u32)>); 5] = [
    ("1920 × 1080", Some((1920, 1080))),
    ("1280 × 720", Some((1280, 720))),
    ("1080 × 1920", Some((1080, 1920))),
    ("1080 × 1080", Some((1080, 1080))),
    ("custom", None),
];

pub struct RecorderDialog {
    kind: SourceKind,
    monitors: Vec<MonitorInfo>,
    windows: Vec<WindowInfo>,
    window_preview: Option<Vec<win::WindowFrame>>,
    source_picker: Option<source_picker::Picker>,
    microphones: Vec<String>,
    monitor: Option<usize>,
    window: Option<usize>,
    region_preset: usize,
    region: [u32; 4],
    fps: u32,
    microphone: Option<String>,
    use_microphone: bool,
    microphone_check: microphone_check::Controller,
    microphone_check_for: Option<Option<String>>,
    system_audio: bool,
    keystrokes: bool,
    countdown: bool,
    remote_visible: bool,
    hardware: bool,
    webcam: WebcamSetup,
    saved_microphone_missing: bool,
    window_error: Option<ct_capture::win::window_target::WindowTargetError>,
}

impl RecorderDialog {
    pub fn new() -> Self {
        Self::new_with_defaults(&Default::default())
    }

    pub fn new_with_defaults(defaults: &crate::settings::RecordingDefaults) -> Self {
        ct_capture::encoders::prepare(defaults.hardware);
        Self::from_devices(
            defaults,
            win::monitors(),
            // The picker reads live windows when it opens, after setup.
            Vec::new(),
            ct_capture::audio::input_devices(),
            WebcamSetup::new_with_defaults(defaults),
        )
    }

    /// Builds a setup from an already enumerated device catalog. It opens no device.
    pub fn from_devices(
        defaults: &crate::settings::RecordingDefaults,
        monitors: Vec<MonitorInfo>,
        windows: Vec<WindowInfo>,
        microphones: Vec<String>,
        webcam: WebcamSetup,
    ) -> Self {
        use crate::settings::RecordingSource;
        let fallback = crate::settings::RecordingDefaults::default();
        let defaults = if defaults.valid() {
            defaults
        } else {
            &fallback
        };
        let monitor = match &defaults.monitor {
            Some(saved) => crate::preferences::resolve_monitor(
                saved,
                monitors
                    .iter()
                    .map(|m| (m.device.as_str(), m.name.as_str())),
            )
            .map(|index| monitors[index].index),
            None => monitors.first().map(|monitor| monitor.index),
        };
        let microphone = defaults.microphone_name.clone();
        let missing_microphone = microphone
            .as_ref()
            .is_some_and(|name| !microphones.contains(name));
        Self {
            webcam,
            kind: match defaults.source {
                RecordingSource::Display => SourceKind::Display,
                RecordingSource::Window => SourceKind::Window,
                RecordingSource::Region => SourceKind::Region,
            },
            windows,
            window_preview: None,
            source_picker: None,
            use_microphone: defaults.microphone && !missing_microphone && !microphones.is_empty(),
            microphones,
            microphone,
            microphone_check: Default::default(),
            microphone_check_for: None,
            monitor,
            window: None,
            region_preset: REGION_PRESETS
                .iter()
                .position(|(_, size)| *size == Some((defaults.region[2], defaults.region[3])))
                .unwrap_or(4),
            region: defaults.region,
            fps: defaults.fps,
            system_audio: defaults.system_audio,
            keystrokes: defaults.keystrokes,
            countdown: defaults.countdown,
            remote_visible: defaults.remote_visible,
            hardware: defaults.hardware,
            monitors,
            saved_microphone_missing: defaults.microphone && missing_microphone,
            window_error: None,
        }
    }

    /// The recorder bar excludes this exact HWND from capture. Other instances
    /// remain eligible even when their title and executable name are identical.
    fn exclude_owner_window(&mut self, owner: Option<usize>) {
        let Some(owner) = owner else { return };
        self.windows.retain(|window| window.handle != owner);
        if self.window == Some(owner) {
            self.window = None;
        }
    }

    /// Offscreen UI harness: use supplied frames without querying or moving native windows.
    pub fn set_window_preview(&mut self, frames: Vec<win::WindowFrame>) {
        self.window_preview = Some(frames);
    }

    pub(crate) fn apply_window_selection(&mut self, window: WindowInfo) {
        self.window = Some(window.handle);
        self.windows = vec![window];
        self.window_error = None;
    }

    /// Whether a camera was found (the webcam row is usable).
    pub fn has_cameras(&self) -> bool {
        self.webcam.has_cameras()
    }

    fn monitor_info(&self) -> Option<&MonitorInfo> {
        let index = self.monitor?;
        self.monitors.iter().find(|m| m.index == index)
    }

    /// Centers a preset region on the selected display.
    fn apply_preset(&mut self) {
        let Some(m) = self.monitor_info().cloned() else {
            return;
        };
        if let Some((w, h)) = REGION_PRESETS[self.region_preset].1
            && let Ok(selection) = m.geometry().preset([w, h])
        {
            self.region = selection.rect();
        }
    }

    fn microphone_missing(&self) -> bool {
        self.microphone
            .as_ref()
            .is_some_and(|name| !self.microphones.contains(name))
    }

    fn saved_microphone_unavailable(&self) -> bool {
        !self.use_microphone && self.saved_microphone_missing && self.microphone_missing()
    }

    fn settings(&self, output: PathBuf) -> Option<RecordingSettings> {
        if self.microphone_check.is_busy() {
            return None;
        }
        if self.kind != SourceKind::Window && self.monitor_info().is_none() {
            return None;
        }
        if self.kind == SourceKind::Region && !self.region_fits_monitor() {
            return None;
        }
        if (self.use_microphone && self.microphone_missing()) || self.webcam.needs_device() {
            return None;
        }
        let source = match self.kind {
            SourceKind::Display => CaptureSource::Monitor(self.monitor?),
            SourceKind::Window => CaptureSource::Window(self.window?),
            SourceKind::Region => CaptureSource::SelectedRegion(
                ct_capture::region::Selection::new(self.monitor_info()?.geometry(), self.region)
                    .ok()?,
            ),
        };
        Some(RecordingSettings {
            source,
            fps: self.fps,
            microphone: (self.use_microphone && !self.microphones.is_empty())
                .then(|| self.microphone.clone()),
            system_audio: self.system_audio,
            keystrokes: self.keystrokes,
            hardware_encoding: self.hardware,
            webcam: self.webcam.settings(),
            output,
        })
    }

    fn region_fits_monitor(&self) -> bool {
        self.monitor_info().is_some_and(|monitor| {
            ct_capture::region::Selection::new(monitor.geometry(), self.region).is_ok()
        })
    }

    pub fn use_region_source(&mut self) {
        self.kind = SourceKind::Region;
    }

    pub fn region(&self) -> [u32; 4] {
        self.region
    }

    pub fn apply_selection(&mut self, selection: ct_capture::region::Selection) {
        if let Some(monitor) = self
            .monitors
            .iter()
            .find(|monitor| monitor.geometry() == *selection.monitor())
        {
            self.monitor = Some(monitor.index);
            self.kind = SourceKind::Region;
            self.region = selection.rect();
            self.region_preset = REGION_PRESETS.len() - 1;
        }
    }
}

impl Default for RecorderDialog {
    fn default() -> Self {
        Self::new()
    }
}

enum Phase {
    Countdown {
        until: Instant,
        settings: RecordingSettings,
        /// The previewing camera, kept running so the recording starts with a picture.
        camera: Option<Webcam>,
        starter: Option<window_start::Starter>,
    },
    Recording(Box<Recorder>),
    Starting(starting::Pending),
    Finishing(finishing::Pending),
}

/// Global hotkeys of the recording bar. A key that cannot be registered (another
/// application already uses it) stays `None`; the other keys work anyway.
struct Hotkeys {
    manager: GlobalHotKeyManager,
    pause: Option<HotKey>,
    stop: Option<HotKey>,
    marker: Option<HotKey>,
}

impl Hotkeys {
    fn unregister(&self) {
        for hotkey in [self.pause, self.stop, self.marker].into_iter().flatten() {
            let _ = self.manager.unregister(hotkey);
        }
    }
}

/// What to undo when the recording bar closes.
struct RestoreInfo {
    hotkeys: Option<Hotkeys>,
    pause_binding: Option<Binding>,
    stop_binding: Option<Binding>,
    marker_binding: Option<Binding>,
    /// Outer and inner window rectangles before switching to the bar.
    window: Option<(egui::Rect, egui::Rect)>,
    /// Coherent backend bounds, before this frame's UI zoom was applied.
    observed_window: Option<crate::app::window_observation::Snapshot>,
    maximized: bool,
    hwnd: Option<usize>,
}

impl RestoreInfo {
    fn pause_key(&self) -> Option<HotKey> {
        self.hotkeys.as_ref().and_then(|h| h.pause)
    }

    fn stop_key(&self) -> Option<HotKey> {
        self.hotkeys.as_ref().and_then(|h| h.stop)
    }

    fn marker_key(&self) -> Option<HotKey> {
        self.hotkeys.as_ref().and_then(|h| h.marker)
    }
}

/// An active recording (including its countdown).
pub struct RecordingSession {
    phase: Phase,
    approved_take: Option<Take>,
    restore: RestoreInfo,
    levels: (f32, f32),
    /// When the discard button was clicked; a second click within [`DISCARD_CONFIRM`]
    /// discards the recording.
    discard_armed: Option<Instant>,
    /// Width requested for the bar window.
    bar_width: f32,
    bar_height: f32,
    palette: super::recorder_palette::State,
    /// When the countdown ended and recording began.
    recording_since: Option<Instant>,
    markers: markers::Feedback,
    drawings: drawings::DrawingControls,
}

/// Default folder for recordings (and narrations).
pub(crate) fn new_recording_path(directory: &Path) -> PathBuf {
    free_recording_path(directory, &crate::recording_paths::filename_stamp(), |p| {
        p.exists()
    })
}

/// `Recording <stamp>.mkv` in `dir`, numbered " (2)", " (3)", … while that name, its
/// cursor log or its webcam file already exists. Local time can repeat (the hour when
/// daylight saving time ends, clock corrections), and the recorder replaces existing
/// files.
fn free_recording_path(dir: &Path, stamp: &str, exists: impl Fn(&Path) -> bool) -> PathBuf {
    (1..)
        .map(|n| match n {
            1 => dir.join(format!("Recording {stamp}.mkv")),
            n => dir.join(format!("Recording {stamp} ({n}).mkv")),
        })
        .find(|path| {
            !exists(path)
                && !exists(&path.with_extension(ct_brand::CURSOR_EXT))
                && !exists(&webcam_path(path))
        })
        .expect("some numbered name is free")
}

pub fn show_dialog(ctx: &Context, app: &mut EditorApp) {
    let Some(mut dialog) = app.state.recorder_dialog.take() else {
        return;
    };
    microphone_check_ui::sync(&mut dialog);
    dialog.exclude_owner_window(app.window_handle);
    if let Some(mut picker) = dialog.source_picker.take() {
        if picker.show(ctx, &mut dialog) {
            dialog.source_picker = Some(picker);
        } else {
            ctx.request_repaint();
        }
        app.state.recorder_dialog = Some(dialog);
        return;
    }
    let previous_source = (dialog.kind, dialog.window);
    let mut start = false;
    let mut close = false;
    let mut select_region = false;
    let mut select_window = false;
    let mut browse = false;
    let modal = Modal::new(Id::new("recorder_dialog")).show_mirrored(ctx, |ui| {
        ui.set_width(500.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(icon::RECORD).size(22.0).color(brand::RECORD));
            ui.heading(tr("recorder-title"));
        });
        if let Some(error) = dialog.window_error {
            ui.colored_label(ui.visuals().error_fg_color, window_start::message(error));
        }
        ui.add_space(8.0);
        Grid::new("recorder_grid")
            .num_columns(2)
            .spacing([16.0, 10.0])
            .show_in_direction(ui, |ui| {
                crate::ui::direction::cells(
                    ui,
                    |ui| {
                        ui.label(tr("recorder-source"));
                    },
                    |ui| {
                        ui.horizontal(|ui| {
                            ui.selectable_value(
                                &mut dialog.kind,
                                SourceKind::Display,
                                format!("{}  {}", icon::MONITOR, tr("source-display")),
                            );
                            ui.selectable_value(
                                &mut dialog.kind,
                                SourceKind::Window,
                                format!("{}  {}", icon::APP_WINDOW, tr("source-window")),
                            );
                            if ui
                                .selectable_value(
                                    &mut dialog.kind,
                                    SourceKind::Region,
                                    format!("{}  {}", icon::SELECTION, tr("source-region")),
                                )
                                .clicked()
                            {
                                dialog.apply_preset();
                            }
                        });
                    },
                );

                match dialog.kind {
                    SourceKind::Region => {
                        crate::ui::direction::cells(
                            ui,
                            |ui| {
                                ui.label(tr("source-display"));
                            },
                            |ui| {
                                let monitors = &dialog.monitors;
                                let label = |m: &MonitorInfo| {
                                    let duplicate = monitors.iter().any(|other| {
                                        other.device != m.device && other.name == m.name
                                    });
                                    format!(
                                        "{} – {} × {}",
                                        crate::preferences::monitor_label(
                                            &m.name, &m.device, duplicate
                                        ),
                                        m.width,
                                        m.height
                                    )
                                };
                                let selected = dialog
                                    .monitor_info()
                                    .map(label)
                                    .unwrap_or_else(|| tr("recorder-pick-display"));
                                let before = dialog.monitor;
                                let response = egui::ComboBox::from_id_salt("rec_monitor")
                                    .width(320.0)
                                    .selected_text(selected)
                                    .show_choices(ui, |ui| {
                                        for m in &dialog.monitors {
                                            ui.selectable_value(
                                                &mut dialog.monitor,
                                                Some(m.index),
                                                label(m),
                                            );
                                        }
                                    })
                                    .response;
                                crate::ui::widgets::accessible_name(
                                    &response,
                                    &tr("source-display"),
                                );
                                if dialog.monitor != before {
                                    dialog.apply_preset();
                                }
                            },
                        );
                    }
                    SourceKind::Window | SourceKind::Display => {
                        let window = dialog.kind == SourceKind::Window;
                        crate::ui::direction::cells(
                            ui,
                            |ui| {
                                ui.label(tr(if window {
                                    "source-window"
                                } else {
                                    "source-display"
                                }));
                            },
                            |ui| {
                                crate::ui::direction::vertical(ui, |ui| {
                                    ui.set_width(320.0);
                                    if !window && let Some(m) = dialog.monitor_info() {
                                        ui.add(
                                            egui::Label::new(source_picker::monitor_label(m))
                                                .truncate(),
                                        );
                                    } else if window
                                        && let Some(window) = dialog
                                            .windows
                                            .iter()
                                            .find(|w| Some(w.handle) == dialog.window)
                                    {
                                        ui.add(egui::Label::new(&window.title).truncate())
                                            .on_hover_text(format!(
                                                "{}\n{}",
                                                window.title, window.process
                                            ));
                                    }
                                    ui.horizontal(|ui| {
                                        let label = tr(if window {
                                            "recorder-pick-window"
                                        } else {
                                            "recorder-pick-display"
                                        });
                                        let button =
                                            ui.button(format!("{}  {label}", icon::SQUARES_FOUR));
                                        crate::ui::widgets::accessible_name(&button, &label);
                                        browse = button.clicked();
                                        if window {
                                            select_window = crate::ui::widgets::icon_button(
                                                ui,
                                                icon::CROSSHAIR,
                                                &tr("recorder-on-desktop"),
                                                true,
                                            )
                                            .clicked();
                                        }
                                    });
                                });
                            },
                        );
                    }
                }

                if dialog.kind == SourceKind::Region {
                    crate::ui::direction::cells(
                        ui,
                        |ui| {
                            ui.label(tr("recorder-region-size"));
                        },
                        |ui| {
                            ui.horizontal(|ui| {
                                let before = dialog.region_preset;
                                egui::ComboBox::from_id_salt("rec_region")
                                    .width(130.0)
                                    .selected_text(region_label(dialog.region_preset))
                                    .show_choices(ui, |ui| {
                                        for i in 0..REGION_PRESETS.len() {
                                            ui.selectable_value(
                                                &mut dialog.region_preset,
                                                i,
                                                region_label(i),
                                            );
                                        }
                                    });
                                if dialog.region_preset != before {
                                    dialog.apply_preset();
                                }
                                let custom = REGION_PRESETS[dialog.region_preset].1.is_none();
                                ui.add_enabled_ui(custom, |ui| {
                                    for (i, label) in ["X", "Y", "W", "H"].iter().enumerate() {
                                        ui.label(*label);
                                        ui.add(
                                            egui::DragValue::new(&mut dialog.region[i])
                                                .range(0..=16384)
                                                .speed(2),
                                        );
                                    }
                                });
                            });
                        },
                    );
                    if dialog.monitor_info().is_some() && !dialog.region_fits_monitor() {
                        crate::ui::direction::cells(
                            ui,
                            |ui| {
                                ui.label("");
                            },
                            |ui| {
                                ui.label(
                                    RichText::new(tr("recorder-region-invalid"))
                                        .small()
                                        .color(ui.visuals().error_fg_color),
                                );
                            },
                        );
                    }
                    crate::ui::direction::cells(
                        ui,
                        |ui| {
                            ui.label(tr("recorder-region-selection"));
                        },
                        |ui| {
                            select_region = ui
                                .add_enabled(
                                    dialog.monitor_info().is_some(),
                                    egui::Button::new(tr("recorder-region-select")),
                                )
                                .clicked();
                        },
                    );
                }

                ui.label(tr("recorder-audio"));
                crate::ui::direction::vertical(ui, |ui| {
                    ui.horizontal(|ui| {
                        let has_microphone = !dialog.microphones.is_empty();
                        let toggle = ui.add_enabled(
                            has_microphone,
                            egui::Checkbox::new(
                                &mut dialog.use_microphone,
                                format!("{}  {}", icon::MICROPHONE, tr("recorder-mic")),
                            ),
                        );
                        if toggle.changed() {
                            dialog.saved_microphone_missing = false;
                        }
                        if dialog.saved_microphone_unavailable() {
                            ui.label(
                                RichText::new(tr("recorder-saved-device-unavailable"))
                                    .small()
                                    .weak(),
                            );
                            return;
                        }
                        if !has_microphone {
                            ui.label(RichText::new(tr("recorder-no-mic")).small().weak());
                            return;
                        }
                        let missing = dialog.microphone_missing();
                        if missing && !dialog.use_microphone {
                            return;
                        }
                        ui.add_enabled_ui(dialog.use_microphone, |ui| {
                            let selected = if missing {
                                tr("recorder-choose-device")
                            } else {
                                dialog
                                    .microphone
                                    .clone()
                                    .unwrap_or_else(|| tr("recorder-default-device"))
                            };
                            let response = egui::ComboBox::from_id_salt("rec_mic")
                                .width(220.0)
                                .truncate()
                                .selected_text(selected)
                                .show_choices(ui, |ui| {
                                    for name in &dialog.microphones {
                                        ui.selectable_value(
                                            &mut dialog.microphone,
                                            Some(name.clone()),
                                            name,
                                        );
                                    }
                                })
                                .response;
                            crate::ui::widgets::accessible_name(&response, &tr("recorder-mic"));
                        });
                    });
                    microphone_check_ui::show(ui, &mut dialog);
                    ui.checkbox(
                        &mut dialog.system_audio,
                        format!("{}  {}", icon::SPEAKER_HIGH, tr("recorder-system-audio")),
                    );
                });
                ui.end_row();

                crate::ui::direction::cells(
                    ui,
                    |ui| {
                        ui.label(tr("recorder-camera"));
                    },
                    |ui| {
                        dialog.webcam.show(ui);
                    },
                );

                crate::ui::direction::cells(
                    ui,
                    |ui| {
                        ui.label(tr("recorder-options"));
                    },
                    |ui| {
                        crate::ui::direction::vertical(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(tr("recorder-fps"));
                                for fps in crate::settings::RecordingDefaults::FRAME_RATES {
                                    ui.selectable_value(&mut dialog.fps, fps, fps.to_string());
                                }
                            });
                            if dialog.fps == ct_capture::HIGH_OUTPUT_FPS {
                                ui.small(tr("recorder-fps-output-help"));
                            }
                            ui.checkbox(&mut dialog.countdown, tr("recorder-countdown"));
                            ui.checkbox(&mut dialog.remote_visible, tr("recorder-remote-visible"));
                            if dialog.remote_visible {
                                ui.small(tr("recorder-remote-visible-help"));
                            }
                            ui.checkbox(&mut dialog.hardware, tr("export-hardware"));
                            ui.checkbox(&mut dialog.keystrokes, tr("recorder-keystrokes"))
                                .on_hover_text(tr("recorder-keystrokes-privacy"));
                        });
                    },
                );
            });
        ui.add_space(6.0);
        let pause = app
            .settings
            .shortcuts
            .bindings(Target::RecorderPause)
            .into_iter()
            .next();
        let stop = app
            .settings
            .shortcuts
            .bindings(Target::RecorderStop)
            .into_iter()
            .next();
        let marker = app
            .settings
            .shortcuts
            .bindings(Target::RecorderMarker)
            .into_iter()
            .next();
        ui.label(
            RichText::new(ct_i18n::tr!(
                "shortcut-recording-hint",
                pause = binding_label(ctx, pause.as_ref()),
                stop = binding_label(ctx, stop.as_ref()),
                marker = binding_label(ctx, marker.as_ref())
            ))
            .small()
            .weak(),
        );
        ui.add_space(10.0);
        ui.with_layout(crate::ui::direction::trailing(ui), |ui| {
            let can_start = dialog.settings(PathBuf::new()).is_some();
            let button = egui::Button::new(
                RichText::new(format!("{}  {}", icon::RECORD, tr("recorder-start")))
                    .color(Color32::WHITE)
                    .strong(),
            )
            .fill(brand::RECORD);
            if ui.add_enabled(can_start, button).clicked() {
                start = true;
            }
            if ui.button(tr("dialog-cancel")).clicked() {
                close = true;
            }
        });
    });
    if modal.should_close() {
        close = true;
    }
    if previous_source != (dialog.kind, dialog.window) {
        dialog.window_error = None;
    }
    if close || select_region || select_window || browse || start {
        dialog.microphone_check.stop();
        dialog.microphone_check_for = None;
    }
    if browse {
        dialog.source_picker = Some(source_picker::Picker::new(ctx, &dialog, app.window_handle));
        app.state.recorder_dialog = Some(dialog);
        ctx.request_repaint();
    } else if select_window {
        app.finish_live_edit();
        app.player.pause();
        if let Err(error) = app.state.recorder_region.open_windows(
            ctx,
            app.window_handle,
            dialog.window_preview.clone(),
            &app.window_observation,
        ) {
            app.notify(ct_i18n::tr!("recorder-window-error", error = error), true);
        }
        app.state.recorder_dialog = Some(dialog);
    } else if select_region {
        let monitor = dialog.monitor_info().map(MonitorInfo::geometry);
        if let Some(monitor) = monitor {
            app.finish_live_edit();
            app.player.pause();
            match app.state.recorder_region.open_observed(
                ctx,
                monitor,
                dialog.region,
                app.window_handle,
                &app.window_observation,
            ) {
                Ok(()) => {}
                Err(error) => {
                    app.notify(ct_i18n::tr!("recorder-region-error", error = error), true)
                }
            }
        }
        app.state.recorder_dialog = Some(dialog);
    } else if start {
        let output = match crate::scene_package::takes::recording_output(app) {
            Ok(Some(path)) => path,
            Ok(None) => new_recording_path(&app.settings.recordings_dir()),
            Err(error) => {
                app.notify(error.to_string(), true);
                app.state.recorder_dialog = Some(dialog);
                return;
            }
        };
        if let Some(settings) = dialog.settings(output) {
            let owner = match crate::scene_package::takes::recording_take(app, &settings.output) {
                Ok(owner) => owner,
                Err(error) => {
                    app.notify(error.to_string(), true);
                    app.state.recorder_dialog = Some(dialog);
                    return;
                }
            };
            let starter = crate::scene_package::takes::take_starter(app)
                .unwrap_or_else(window_start::managed_starter);
            let profile = StartProfile {
                countdown: dialog.countdown,
                approved_take: owner,
                starter,
            };
            match begin_with_profile(
                ctx,
                app,
                settings,
                profile,
                dialog.remote_visible,
                || dialog.webcam.take_camera(),
                ct_capture::win::window_target::check,
            ) {
                Ok(()) => {}
                Err(error) => {
                    dialog.window_error = Some(error);
                    app.state.recorder_dialog = Some(dialog);
                }
            }
        }
    } else if !close {
        app.state.recorder_dialog = Some(dialog);
    }
}

fn region_label(i: usize) -> String {
    match REGION_PRESETS[i] {
        (_, None) => tr("recorder-region-custom"),
        (label, Some(_)) => label.to_owned(),
    }
}

/// Validates the chosen target before taking preview ownership or changing the editor.
/// The running camera is taken only when countdown can begin.
#[cfg(test)]
fn begin(
    ctx: &Context,
    app: &mut EditorApp,
    settings: RecordingSettings,
    countdown: bool,
    remote_visible: bool,
    take_camera: impl FnOnce() -> Option<Webcam>,
    inspect: impl FnOnce(usize) -> Result<(), ct_capture::win::window_target::WindowTargetError>,
) -> Result<(), ct_capture::win::window_target::WindowTargetError> {
    begin_with_profile(
        ctx,
        app,
        settings,
        StartProfile {
            countdown,
            approved_take: None,
            starter: window_start::managed_starter(),
        },
        remote_visible,
        take_camera,
        inspect,
    )
}

fn begin_with_profile(
    ctx: &Context,
    app: &mut EditorApp,
    settings: RecordingSettings,
    profile: StartProfile,
    remote_visible: bool,
    take_camera: impl FnOnce() -> Option<Webcam>,
    inspect: impl FnOnce(usize) -> Result<(), ct_capture::win::window_target::WindowTargetError>,
) -> Result<(), ct_capture::win::window_target::WindowTargetError> {
    let guided = profile.approved_take.as_ref().is_some_and(Take::is_guided);
    let owner = profile.approved_take.clone();
    let Some(session) = prepare_recording(ctx, app, settings, profile, take_camera, inspect)?
    else {
        return Ok(());
    };
    if let Some(hwnd) = session.restore.hwnd {
        win::exclude_from_capture(hwnd, !remote_visible);
    }
    if let Some(owner) = owner {
        owner.set(RecordingState::Countdown);
    }
    if guided {
        enter_recording_bar(ctx, app, session);
        return Ok(());
    }
    if app.settings.recording.remote_visible != remote_visible {
        app.settings.recording.remote_visible = remote_visible;
        app.save_settings();
    }
    enter_recording_bar(ctx, app, session);
    Ok(())
}

struct StartProfile {
    countdown: bool,
    approved_take: Option<Take>,
    starter: ApprovedStarter,
}

fn prepare_recording(
    ctx: &Context,
    app: &mut EditorApp,
    settings: RecordingSettings,
    profile: StartProfile,
    take_camera: impl FnOnce() -> Option<Webcam>,
    inspect: impl FnOnce(usize) -> Result<(), ct_capture::win::window_target::WindowTargetError>,
) -> Result<Option<RecordingSession>, ct_capture::win::window_target::WindowTargetError> {
    if microphone_check::is_busy() {
        return Ok(None);
    }
    let StartProfile {
        countdown,
        approved_take,
        starter,
    } = profile;
    if app.recording.is_some() {
        return Ok(None);
    }
    // Defend stale/direct setup paths before any player, hotkey, window or
    // recording change. The visible picker already removes this exact HWND.
    if matches!((&settings.source, app.window_handle),
        (CaptureSource::Window(handle), Some(owner)) if *handle == owner)
    {
        return Ok(None);
    }
    window_start::check_source(&settings.source, inspect)?;
    restore_commands::cancel(ctx);
    let camera = take_camera();
    // A narration in progress ends here; it would record the screen recording's sound.
    if approved_take.is_none() {
        crate::ui::narration::finish(app);
    }
    app.player.pause();
    app.preview = None;
    let (restore, maximized) = ctx.input(|i| {
        let v = i.viewport();
        (v.outer_rect.zip(v.inner_rect), v.maximized.unwrap_or(false))
    });
    let pause_binding = app
        .settings
        .shortcuts
        .bindings(Target::RecorderPause)
        .into_iter()
        .next();
    let stop_binding = app
        .settings
        .shortcuts
        .bindings(Target::RecorderStop)
        .into_iter()
        .next();
    let marker_binding = app
        .settings
        .shortcuts
        .bindings(Target::RecorderMarker)
        .into_iter()
        .next();
    let has_hotkeys = approved_take.is_none() || app.window_handle.is_some();
    let session = RecordingSession {
        approved_take,
        phase: Phase::Countdown {
            until: Instant::now() + if countdown { COUNTDOWN } else { Duration::ZERO },
            settings,
            camera,
            starter: Some(starter),
        },
        restore: RestoreInfo {
            hotkeys: has_hotkeys
                .then(|| {
                    register_hotkeys(
                        pause_binding
                            .as_ref()
                            .and_then(crate::shortcuts::native::hotkey),
                        stop_binding
                            .as_ref()
                            .and_then(crate::shortcuts::native::hotkey),
                        marker_binding
                            .as_ref()
                            .and_then(crate::shortcuts::native::hotkey),
                    )
                })
                .flatten(),
            pause_binding,
            stop_binding,
            marker_binding,
            window: restore,
            observed_window: app.window_observation.capture(ctx),
            maximized,
            hwnd: app.window_handle,
        },
        levels: (0.0, 0.0),
        discard_armed: None,
        recording_since: None,
        bar_width: BAR_SIZE[0],
        bar_height: BAR_SIZE[1],
        palette: Default::default(),
        markers: markers::Feedback::default(),
        drawings: drawings::DrawingControls::default(),
    };
    Ok(Some(session))
}

fn enter_recording_bar(ctx: &Context, app: &mut EditorApp, session: RecordingSession) {
    // Compact bar at the top centre of the screen.
    if session.restore.maximized {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
    }
    ctx.send_viewport_cmd(ViewportCommand::Decorations(false));
    ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(BAR_SIZE[0], BAR_SIZE[1])));
    ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
    bar_placement::place(ctx, app.window_handle, win::window_monitor);
    app.recording = Some(session);
}

/// Registers each hotkey on its own, so a key taken by another application does not
/// keep the others from working.
fn register_hotkeys(
    pause: Option<HotKey>,
    stop: Option<HotKey>,
    marker: Option<HotKey>,
) -> Option<Hotkeys> {
    if pause.is_none() && stop.is_none() && marker.is_none() {
        return None;
    }
    let manager = GlobalHotKeyManager::new()
        .map_err(|err| log::warn!("global hotkeys unavailable: {err}"))
        .ok()?;
    let register = |hotkey: HotKey| match manager.register(hotkey) {
        Ok(()) => Some(hotkey),
        Err(err) => {
            log::warn!("hotkey {hotkey} unavailable: {err}");
            None
        }
    };
    let (pause, stop, marker) = (
        pause.and_then(register),
        stop.and_then(register),
        marker.and_then(register),
    );
    Some(Hotkeys {
        manager,
        pause,
        stop,
        marker,
    })
}

/// A warning sign on the bar when hotkeys could not be registered.
fn hotkey_warning(ui: &mut Ui, restore: &RestoreInfo) {
    let missing: Vec<String> = [
        (restore.pause_binding.as_ref(), restore.pause_key()),
        (restore.stop_binding.as_ref(), restore.stop_key()),
        (restore.marker_binding.as_ref(), restore.marker_key()),
    ]
    .into_iter()
    .filter(|(binding, hotkey)| binding.is_some() && hotkey.is_none())
    .map(|(binding, _)| {
        ct_i18n::tr!(
            "recorder-hotkey-unavailable",
            key = binding_label(ui.ctx(), binding)
        )
    })
    .collect();
    if !missing.is_empty() {
        let warning = ui
            .label(
                RichText::new(icon::WARNING)
                    .size(16.0)
                    .color(brand::PLAYHEAD),
            )
            .on_hover_text(missing.join("\n"));
        crate::ui::widgets::accessible_name(&warning, &missing.join("\n"));
    }
}

fn binding_label(ctx: &Context, binding: Option<&Binding>) -> String {
    binding
        .and_then(|b| b.for_platform(Platform::current()))
        .map(|shortcut| ctx.format_shortcut(&shortcut))
        .unwrap_or_else(|| tr("shortcut-unassigned"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BarAction {
    ToggleDrawings,
    Drawing(super::recorder_palette::DrawingCommand),
    OpenPalette,
    TogglePause,
    Stop,
    Marker,
    /// First click on the discard button: ask for a second one.
    ArmDiscard,
    Discard,
}

/// What a click on the discard button does, given how long ago it was armed.
fn discard_click(armed: Option<Duration>) -> Option<BarAction> {
    match armed {
        None => Some(BarAction::ArmDiscard),
        Some(armed) if armed < DISCARD_DOUBLE_CLICK => None,
        Some(_) => Some(BarAction::Discard),
    }
}

/// The controls at the right end of the recording bar, laid out right to left: Stop,
/// Pause and, set apart from them, Discard. `discard_armed` tells how long ago the
/// discard button was clicked once, while it waits for the confirming click.
///
/// The discard button keeps its place and size when armed; only its colour changes,
/// to amber rather than the red of Stop. Its question appears on the far side, in
/// room that is always kept free for it. So no click aimed at another control can
/// land on the confirmation.
fn recording_controls(
    ui: &mut Ui,
    restore: &RestoreInfo,
    paused: bool,
    discard_armed: Option<Duration>,
) -> Option<BarAction> {
    let mut action = None;
    let stop = egui::Button::new(
        RichText::new(format!("{}  {}", icon::STOP, tr("recorder-stop"))).color(Color32::WHITE),
    )
    .fill(brand::RECORD);
    let stop_label = binding_label(ui.ctx(), restore.stop_binding.as_ref());
    let stop_hint = match (restore.stop_binding.as_ref(), restore.stop_key()) {
        (_, Some(_)) => stop_label,
        (Some(_), None) => ct_i18n::tr!("recorder-hotkey-unavailable", key = stop_label),
        (None, None) => tr("recorder-stop"),
    };
    if ui.add(stop).on_hover_text(stop_hint).clicked() {
        action = Some(BarAction::Stop);
    }
    let (glyph, label) = if paused {
        (icon::PLAY, "recorder-resume")
    } else {
        (icon::PAUSE, "recorder-pause")
    };
    let pause_hint = match restore.pause_key() {
        Some(_) => format!(
            "{} ({})",
            tr(label),
            binding_label(ui.ctx(), restore.pause_binding.as_ref())
        ),
        None => tr(label),
    };
    let response = ui.button(RichText::new(glyph).size(16.0));
    crate::ui::widgets::accessible_name(&response, &tr(label));
    if response.on_hover_text(pause_hint).clicked() {
        action = Some(BarAction::TogglePause);
    }
    if markers::button(
        ui,
        paused,
        &binding_label(ui.ctx(), restore.marker_binding.as_ref()),
        restore.marker_key().is_some(),
    ) {
        action = Some(BarAction::Marker);
    }
    ui.add_space(12.0);
    let trash = RichText::new(icon::TRASH).size(16.0);
    let discard = match discard_armed {
        Some(_) => egui::Button::new(trash.color(BAR_FILL)).fill(brand::PLAYHEAD),
        None => egui::Button::new(trash),
    };
    let response = ui.add(discard);
    crate::ui::widgets::accessible_name(&response, &tr("recorder-discard"));
    if response.on_hover_text(tr("recorder-discard")).clicked() {
        action = discard_click(discard_armed).or(action);
    }
    ui.add_visible(
        discard_armed.is_some(),
        egui::Label::new(
            RichText::new(tr("recorder-discard-confirm"))
                .strong()
                .color(brand::PLAYHEAD),
        )
        .selectable(false),
    );
    if palette_button(ui) {
        action = Some(BarAction::OpenPalette);
    }
    if drawings::button(ui) {
        action = Some(BarAction::ToggleDrawings);
    }
    action
}

fn palette_button(ui: &mut Ui) -> bool {
    super::widgets::icon_button(ui, icon::COMMAND, &tr("action-command-palette"), true).clicked()
}

fn command_action(
    command: super::recorder_palette::BarCommand,
    phase: super::recorder_palette::Phase,
    discard_armed: Option<Duration>,
) -> Option<BarAction> {
    use super::recorder_palette::BarCommand;
    if !command.enabled(phase) {
        return None;
    }
    match command {
        BarCommand::Pause | BarCommand::Resume => Some(BarAction::TogglePause),
        BarCommand::Stop => Some(BarAction::Stop),
        BarCommand::Marker => Some(BarAction::Marker),
        BarCommand::DrawingTools => Some(BarAction::ToggleDrawings),
        BarCommand::Drawing(command) => Some(BarAction::Drawing(command)),
        BarCommand::Cancel => Some(BarAction::Discard),
        BarCommand::Discard => discard_click(discard_armed),
    }
}

enum Outcome {
    Stop,
    Discard,
}

/// Applies native hotkeys in queue order, including a marker immediately before Stop.
fn apply_bar_action(session: &mut RecordingSession, action: BarAction) -> Option<Outcome> {
    match action {
        BarAction::OpenPalette => {
            session.drawings.close_tools();
            session.palette.toggle();
        }
        BarAction::ToggleDrawings => {
            session.palette.close();
            session.drawings.toggle();
        }
        BarAction::Drawing(command) => {
            if let Phase::Recording(recorder) = &session.phase {
                session
                    .drawings
                    .apply_from_palette(command, recorder.is_paused(), |at, event| {
                        recorder.record_drawing_at(at, event)
                    });
            }
        }
        BarAction::TogglePause => {
            session.drawings.cancel_draft();
            session.discard_armed = None;
            if let Phase::Recording(recorder) = &session.phase {
                if recorder.is_paused() {
                    recorder.resume()
                } else {
                    recorder.pause()
                }
                if let Some(take) = &session.approved_take {
                    take.set(if recorder.is_paused() {
                        RecordingState::Paused
                    } else {
                        RecordingState::Recording
                    });
                }
            }
        }
        BarAction::Marker => {
            if let Phase::Recording(recorder) = &session.phase {
                let label = ct_i18n::tr!(
                    "recorder-marker-label",
                    number = (session.markers.count + 1) as i64
                );
                session.markers.accept(recorder.add_marker(label));
            }
        }
        BarAction::Stop => return Some(Outcome::Stop),
        BarAction::ArmDiscard => session.discard_armed = Some(Instant::now()),
        BarAction::Discard => return Some(Outcome::Discard),
    }
    None
}

fn advance_countdown(ctx: &Context, app: &mut EditorApp) {
    let registry = app.recording_registry().cloned();
    if let Some(session) = app.recording.as_mut()
        && let Phase::Countdown {
            until,
            settings,
            camera,
            starter,
        } = &mut session.phase
        && Instant::now() >= *until
        && let Some(starter) = starter.take()
    {
        let mut pending =
            starting::Pending::new(settings.clone(), camera.take(), registry, starter);
        if let Some(folder) = session.approved_take.as_ref().and_then(Take::folder) {
            pending.keep_folder(folder);
        }
        pending.start(ctx);
        session.phase = Phase::Starting(pending);
        if let Some(take) = &session.approved_take {
            take.set(RecordingState::Starting);
        }
    }
}

fn recording_hotkeys(
    session: &mut RecordingSession,
    events: impl Iterator<Item = GlobalHotKeyEvent>,
) -> Option<Outcome> {
    let mut outcome = None;
    // The encoder stopped by itself (full disk, encoder error): end the session now
    // instead of counting on while nothing is written.
    if let Phase::Recording(recorder) = &session.phase
        && recorder.has_failed()
    {
        outcome = Some(Outcome::Stop);
    }

    let (pause_key, stop_key, marker_key) = (
        session.restore.pause_key(),
        session.restore.stop_key(),
        session.restore.marker_key(),
    );
    for event in events {
        if event.state == HotKeyState::Pressed {
            let action = if pause_key.is_some_and(|k| k.id() == event.id) {
                Some(BarAction::TogglePause)
            } else if stop_key.is_some_and(|k| k.id() == event.id) {
                Some(BarAction::Stop)
            } else if marker_key.is_some_and(|k| k.id() == event.id) {
                Some(BarAction::Marker)
            } else {
                None
            };
            if let Some(action) = action
                && outcome.is_none()
            {
                outcome = apply_bar_action(session, action);
            }
        }
    }
    outcome
}

fn restore_after_hidden_stop(ctx: &Context) {
    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(ViewportCommand::Focus);
    ctx.request_repaint();
}

/// eframe skips UI passes for minimized windows. Drive the capture clock and
/// drain the registered keys here until Stop brings the finalizer back on screen.
pub(crate) fn tick_hidden(ctx: &Context, app: &mut EditorApp) {
    if app.recording.is_none() || !ctx.input(|input| input.viewport().visible() == Some(false)) {
        return;
    }
    ctx.request_repaint_after(Duration::from_millis(100));
    if ctx.input(|input| input.viewport().close_requested()) {
        close_requested(ctx, app);
        restore_after_hidden_stop(ctx);
        return;
    }
    let session = app.recording.as_mut().unwrap();
    match &session.phase {
        Phase::Finishing(_) => restore_after_hidden_stop(ctx),
        Phase::Starting(_) => {
            if starting::hotkeys(ctx, session) {
                restore_after_hidden_stop(ctx);
            }
            starting::poll(ctx, app);
        }
        Phase::Recording(_) | Phase::Countdown { .. } => {
            if let Some(outcome) =
                recording_hotkeys(session, GlobalHotKeyEvent::receiver().try_iter())
            {
                finish_session(ctx, app, outcome);
                restore_after_hidden_stop(ctx);
            } else {
                advance_countdown(ctx, app);
            }
        }
    }
}

/// True when this pass has already dispatched Stop/Cancel and must not start or
/// draw the previous phase again.
fn close_requested(ctx: &Context, app: &mut EditorApp) -> bool {
    if ctx.input(|input| input.viewport().close_requested()) {
        // Taskbar Close and Alt+F4 are safe Stop requests. Keep ownership until
        // background cleanup/import completes, just like the visible Stop button.
        ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        match app.recording.as_mut().map(|session| &mut session.phase) {
            Some(Phase::Starting(pending)) => pending.cancel(ctx),
            Some(Phase::Finishing(_)) => {}
            Some(Phase::Countdown { .. } | Phase::Recording(_)) => {
                finish_session(ctx, app, Outcome::Stop);
                return true;
            }
            None => return true,
        }
    }
    false
}

/// Draws the recording bar instead of the editor.
pub fn show_bar(ui: &mut Ui, app: &mut EditorApp) {
    if approved::close_approved(ui.ctx(), app) {
        return;
    }
    if close_requested(ui.ctx(), app) {
        return;
    }
    advance_countdown(ui.ctx(), app);
    if app
        .recording
        .as_ref()
        .is_some_and(|session| matches!(session.phase, Phase::Starting(_)))
    {
        starting::show(ui, app);
        return;
    }
    if app
        .recording
        .as_ref()
        .is_some_and(|session| matches!(session.phase, Phase::Finishing(_)))
    {
        finishing::show(ui, app);
        return;
    }
    let ctx = ui.ctx().clone();
    let shortcuts = app.settings.shortcuts.clone();
    ctx.request_repaint_after(Duration::from_millis(100));
    let mut outcome;
    {
        let Some(session) = app.recording.as_mut() else {
            return;
        };
        session.palette.consume_shortcut(&ctx, &shortcuts);
        if session.palette.is_open() {
            session.drawings.close_tools();
        }
        if let Phase::Recording(recorder) = &session.phase {
            session.drawings.tick(&ctx, recorder, session.restore.hwnd);
        }

        outcome = recording_hotkeys(session, GlobalHotKeyEvent::receiver().try_iter());
        let mut action = None;
        if session
            .discard_armed
            .is_some_and(|at| at.elapsed() >= DISCARD_CONFIRM)
        {
            session.discard_armed = None;
        }
        let discard_armed = session.discard_armed.map(|at| at.elapsed());

        let mut cadence_height = 0.0;
        let needed_width = egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BAR_FILL)
                    .inner_margin(egui::Margin::symmetric(BAR_MARGIN, 8)),
            )
            .show(ui, |ui| {
                // Dragging the bar background moves the window.
                let header = egui::Rect::from_min_size(
                    ui.max_rect().min,
                    vec2(ui.available_width(), BAR_SIZE[1] - 16.0),
                );
                let drag = ui.interact(header, Id::new("bar_drag"), egui::Sense::drag());
                if drag.drag_started() {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
                let row = ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), BAR_SIZE[1] - 16.0),
                    Layout::left_to_right(egui::Align::Center),
                    |ui| match &session.phase {
                        Phase::Starting(_) | Phase::Finishing(_) => {
                            unreachable!("handled before bar actions")
                        }
                        Phase::Countdown { until, .. } => {
                            let left = until
                                .saturating_duration_since(Instant::now())
                                .as_secs_f32()
                                .ceil() as i64;
                            ui.label(RichText::new(icon::RECORD).size(20.0).color(brand::RECORD));
                            ui.label(
                                RichText::new(ct_i18n::tr!("recorder-starting-in", seconds = left))
                                    .size(16.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                            hotkey_warning(ui, &session.restore);
                            if let Some(owner) = &session.approved_take {
                                ui.label(RichText::new(take_label(owner)).color(Color32::WHITE));
                            }
                            let left_width = ui.min_rect().width();
                            let right =
                                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                                    // Nothing has been recorded yet: cancelling needs no confirmation.
                                    if ui.button(tr("dialog-cancel")).clicked() {
                                        action = Some(BarAction::Discard);
                                    }
                                    if palette_button(ui) {
                                        action = Some(BarAction::OpenPalette);
                                    }
                                });
                            left_width + ui.spacing().item_spacing.x + right.response.rect.width()
                        }
                        Phase::Recording(recorder) => {
                            let paused = recorder.is_paused();
                            let (mic, system) = recorder.levels();
                            session.levels = (
                                mic.unwrap_or(0.0).max(session.levels.0 * 0.85),
                                system.unwrap_or(0.0).max(session.levels.1 * 0.85),
                            );
                            let blink = (ui.input(|i| i.time) * 2.0) as i64 % 2 == 0;
                            let dot = if paused || blink {
                                brand::RECORD
                            } else {
                                brand::RECORD.gamma_multiply(0.35)
                            };
                            ui.label(RichText::new(icon::RECORD).size(20.0).color(dot));
                            ui.label(
                                RichText::new(format_elapsed(recorder.elapsed()))
                                    .size(17.0)
                                    .monospace()
                                    .color(Color32::WHITE),
                            );
                            hotkey_warning(ui, &session.restore);
                            level_meter(ui, session.levels.0, icon::MICROPHONE, mic.is_some());
                            level_meter(ui, session.levels.1, icon::SPEAKER_HIGH, system.is_some());
                            webcam_indicator(ui, recorder);
                            session.markers.show(ui);
                            if let Some(owner) = &session.approved_take {
                                ui.label(RichText::new(take_label(owner)).color(Color32::WHITE));
                            }
                            let left_width = ui.min_rect().width();
                            let right =
                                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                                    let clicked = recording_controls(
                                        ui,
                                        &session.restore,
                                        paused,
                                        discard_armed,
                                    );
                                    if clicked.is_some() {
                                        action = clicked;
                                    }
                                });
                            left_width + ui.spacing().item_spacing.x + right.response.rect.width()
                        }
                    },
                );
                let needed_width = row.inner;
                if let Phase::Recording(recorder) = &session.phase
                    && let Some(label) =
                        cadence::show(ui, recorder.screen_cadence(), &ct_i18n::translator())
                {
                    cadence_height = label.rect.height() + ui.spacing().item_spacing.y;
                }
                if session.drawings.open
                    && let Phase::Recording(recorder) = &session.phase
                {
                    session.drawings.show(ui, recorder.is_paused());
                }
                if session.palette.is_open() {
                    ui.separator();
                    let phase = match &session.phase {
                        Phase::Starting(_) | Phase::Finishing(_) => {
                            unreachable!("handled before bar actions")
                        }
                        Phase::Countdown { .. } => super::recorder_palette::Phase::Countdown,
                        Phase::Recording(recorder) if recorder.is_paused() => {
                            super::recorder_palette::Phase::Paused
                        }
                        Phase::Recording(_) => super::recorder_palette::Phase::Recording,
                    };
                    if let Some(command) = super::recorder_palette::show_with_drawings(
                        ui,
                        &mut session.palette,
                        phase,
                        discard_armed.is_some(),
                        |command| session.drawings.can_apply(command),
                    ) {
                        action = command_action(command, phase, discard_armed);
                    }
                }
                needed_width
            })
            .inner;
        // Longer translations, the discard confirmation and the hotkey warning can need
        // more room than the bar has.
        if session
            .recording_since
            .is_some_and(|at| at.elapsed() < CLICK_GUARD)
        {
            action = None;
        }
        if let Phase::Recording(recorder) = &session.phase {
            session.drawings.flush_commands(recorder);
        }
        if let Some(action) = action
            && outcome.is_none()
        {
            outcome = apply_bar_action(session, action);
        }
        let needed_width = (needed_width + 2.0 * BAR_MARGIN as f32)
            .ceil()
            .max(if session.palette.is_open() || session.drawings.open {
                520.0
            } else {
                BAR_SIZE[0]
            })
            .max(session.bar_width);
        let height = if session.palette.is_open() {
            SEARCH_HEIGHT
        } else if session.drawings.open {
            260.0
        } else {
            BAR_SIZE[1]
        } + cadence_height;
        if needed_width > session.bar_width || height != session.bar_height {
            resize_bar(&ctx, session.bar_width, needed_width, height);
            session.bar_width = needed_width;
            session.bar_height = height;
        }
    }

    let Some(outcome) = outcome else { return };
    finish_session(&ctx, app, outcome);
}

fn finish_session(ctx: &Context, app: &mut EditorApp, outcome: Outcome) {
    let Some(mut session) = app.recording.take() else {
        return;
    };
    session.drawings.close();
    if matches!(&outcome, Outcome::Stop | Outcome::Discard)
        && let Phase::Recording(recorder) = session.phase
    {
        let operation = if matches!(outcome, Outcome::Stop) {
            finishing::Operation::Stop
        } else {
            finishing::Operation::Discard
        };
        if let Some(take) = &session.approved_take {
            take.set(RecordingState::Retiring);
        }
        let pending = finishing::Pending::recorder(
            recorder,
            operation,
            session.approved_take.as_ref().and_then(Take::folder),
        );
        finishing::install(
            ctx,
            app,
            RecordingSession {
                phase: Phase::Finishing(pending),
                ..session
            },
        );
        return;
    }
    if let Phase::Countdown {
        settings,
        camera: Some(camera),
        starter,
        ..
    } = session.phase
    {
        let mut pending = starting::Pending::cancelled_countdown(settings, camera, starter);
        pending.start(ctx);
        app.recording = Some(RecordingSession {
            phase: Phase::Starting(pending),
            recording_since: None,
            ..session
        });
        return;
    }
    let hwnd = session.restore.hwnd;
    let marker_error = session.markers.error;
    if let Some(take) = &session.approved_take {
        take.set(RecordingState::Cancelled);
    }
    restore_window(ctx, session.restore);
    show_in_capture(hwnd);
    if let Some(error) = marker_error {
        app.notify(ct_i18n::tr!("recorder-marker-failed", error = error), true);
    }
}

/// Lets screen captures see the window again. Only once the recording has stopped:
/// until then the bar would show in its last pictures.
fn show_in_capture(hwnd: Option<usize>) {
    if let Some(hwnd) = hwnd {
        win::exclude_from_capture(hwnd, false);
    }
}

fn take_label(owner: &Take) -> String {
    tr(if owner.is_guided() {
        "take-session-recording-active"
    } else {
        "automation-recording-active"
    })
}

/// The files a recording writes.
struct RecordedFiles {
    video: PathBuf,
    cursor: PathBuf,
    /// Where the webcam was recorded to, if it was.
    webcam: Option<PathBuf>,
}

/// Reports a recording that ended with an error. The recorder finishes the file as far
/// as it can, so the pictures written until then are imported (with the webcam). A file
/// without any (only its header was written) is removed together with the others.
fn report_failure(app: &mut EditorApp, err: RecorderError, files: RecordedFiles) {
    let error = window_start::error_text(&err);
    let webcam = files.webcam.filter(|path| path.exists());
    match err {
        RecorderError::Interrupted { frames: 1.., .. } => {
            let shown = files.video.display().to_string();
            app.notify(
                ct_i18n::tr!("recorder-failed-partial", error = error, path = shown),
                true,
            );
            app.import_recording_with_webcam(files.video, files.cursor, webcam);
        }
        RecorderError::Interrupted { frames: 0, .. } => {
            for file in [Some(files.video), Some(files.cursor), webcam]
                .into_iter()
                .flatten()
            {
                let _ = std::fs::remove_file(file);
            }
            app.notify(ct_i18n::tr!("recorder-failed", error = error), true);
        }
        // How much was written is unknown (the encoder crashed): keep the files.
        _ => app.notify(ct_i18n::tr!("recorder-failed", error = error), true),
    }
}

/// Widens the bar window to both sides, so it stays where it was centered. It never
/// shrinks during a recording, so the controls do not jump around.
fn resize_bar(ctx: &Context, from: f32, to: f32, height: f32) {
    ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(to, height)));
    if let Some(outer) = ctx.input(|i| i.viewport().outer_rect) {
        let left = outer.min.x - (to - from) / 2.0;
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(egui::pos2(
            left,
            outer.min.y,
        )));
    }
}

/// Turns the bar back into the editor window (which [`show_in_capture`] makes visible
/// to screen captures again).
fn restore_window(ctx: &Context, restore: RestoreInfo) {
    if let Some(hotkeys) = &restore.hotkeys {
        hotkeys.unregister();
    }
    let bounds = restore
        .observed_window
        .map(|snapshot| restore_commands::Bounds::Physical {
            position: snapshot.outer.min,
            size: snapshot.inner.size(),
            native_scale: snapshot.native_scale,
        })
        .or_else(|| {
            restore
                .window
                .map(|(outer, inner)| restore_commands::Bounds::Logical {
                    position: outer.min,
                    size: inner.size(),
                })
        });
    restore_commands::submit(
        ctx,
        restore_commands::Request {
            bounds,
            maximized: restore.maximized,
        },
    );
}

fn format_elapsed(t: Time) -> String {
    let s = t.as_seconds() as u64;
    format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
}

/// A camera sign on the bar while the webcam is recorded; amber, with the reason on
/// hover, when the webcam failed (the screen recording goes on).
fn webcam_indicator(ui: &mut Ui, recorder: &Recorder) {
    if !recorder.has_webcam() {
        return;
    }
    match recorder.webcam_error() {
        None => ui
            .label(RichText::new(icon::WEBCAM).color(Color32::GRAY))
            .on_hover_text(tr("recorder-webcam")),
        Some(error) => ui
            .label(
                RichText::new(icon::WEBCAM_SLASH)
                    .size(16.0)
                    .color(brand::PLAYHEAD),
            )
            .on_hover_text(ct_i18n::tr!(
                "recorder-webcam-stopped-live",
                error = webcam_error_text(&error)
            )),
    };
}

fn level_meter(ui: &mut Ui, level: f32, glyph: &str, active: bool) {
    if !active {
        return;
    }
    ui.label(RichText::new(glyph).color(Color32::GRAY));
    let (rect, _) = ui.allocate_exact_size(vec2(46.0, 8.0), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 3, Color32::from_gray(50));
    // Perceptual scale: dB from -60 to 0.
    let db = 20.0 * level.max(1e-6).log10();
    let fill = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
    let color = if fill > 0.92 {
        brand::RECORD
    } else if fill > 0.75 {
        brand::PLAYHEAD
    } else {
        Color32::from_rgb(0x2F, 0x9E, 0x6E)
    };
    painter.rect_filled(
        egui::Rect::from_min_size(rect.min, vec2(rect.width() * fill, rect.height())),
        3,
        color,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn recording_names_never_reuse_existing_files() {
        let dir = Path::new("Videos");
        let stamp = "2026-10-25 02-30-15";
        let name = |n: &str| dir.join(format!("Recording {stamp}{n}.mkv"));
        let free =
            |taken: &[PathBuf]| free_recording_path(dir, stamp, |p| taken.contains(&p.to_owned()));
        assert_eq!(free(&[]), name(""));
        // The same local time again (the hour repeated when daylight saving time ends).
        assert_eq!(free(&[name("")]), name(" (2)"));
        // A leftover cursor log or webcam file counts as taken, too.
        let cursor_log = name(" (2)").with_extension(ct_brand::CURSOR_EXT);
        assert_eq!(free(&[name(""), cursor_log.clone()]), name(" (3)"));
        let webcam = webcam_path(&name(" (3)"));
        assert_eq!(free(&[name(""), cursor_log, webcam]), name(" (4)"));
    }

    #[test]
    fn a_hotkey_used_elsewhere_does_not_block_the_other() {
        use global_hotkey::Error::AlreadyRegistered;
        use global_hotkey::hotkey::{Code, Modifiers};
        // Rarely used keys. Hotkeys belong to the whole desktop session, so another test
        // run or a program may hold them right now; the test copes with that.
        let (taken, free) = (Code::F23, Code::F24);
        let modifiers = Some(Modifiers::CONTROL | Modifiers::SHIFT);
        let (taken_key, free_key) = (HotKey::new(modifiers, taken), HotKey::new(modifiers, free));
        let other = GlobalHotKeyManager::new().expect("hotkey manager");
        match other.register(taken_key) {
            // Held by someone else is just as good.
            Ok(()) | Err(AlreadyRegistered(_)) => {}
            Err(err) => panic!("registering F23: {err}"),
        }
        let hotkeys = register_hotkeys(Some(taken_key), Some(free_key), Some(taken_key))
            .expect("hotkey manager");
        assert_eq!(hotkeys.pause, None, "F23 is taken");
        assert_eq!(
            hotkeys.marker, None,
            "the marker key collision is independent"
        );
        let probe = GlobalHotKeyManager::new().expect("hotkey manager");
        match hotkeys.stop {
            Some(stop) => {
                assert_eq!(stop, free_key);
                assert!(
                    matches!(probe.register(free_key), Err(AlreadyRegistered(_))),
                    "F24 stays registered although F23 was not available"
                );
                hotkeys.unregister();
                // Only this manager's own registration counts here, not anyone else's.
                assert!(hotkeys.manager.unregister(free_key).is_err(), "released");
            }
            None => assert!(
                matches!(probe.register(free_key), Err(AlreadyRegistered(_))),
                "F24 is free but was not registered"
            ),
        }
        let _ = other.unregister(taken_key);
    }

    #[test]
    fn discarding_takes_a_second_click_that_is_no_double_click() {
        assert_eq!(discard_click(None), Some(BarAction::ArmDiscard));
        assert_eq!(discard_click(Some(Duration::from_millis(150))), None);
        assert_eq!(
            discard_click(Some(Duration::from_millis(900))),
            Some(BarAction::Discard)
        );
    }

    /// Screen rectangles of Stop, Pause, Marker and Discard on a recording bar.
    fn control_rects(discard_armed: Option<Duration>) -> [egui::Rect; 4] {
        let restore = RestoreInfo {
            hotkeys: None,
            pause_binding: None,
            stop_binding: None,
            marker_binding: None,
            window: None,
            observed_window: None,
            maximized: false,
            hwnd: None,
        };
        let mut harness = egui_kittest::Harness::builder()
            .with_size(vec2(BAR_SIZE[0], BAR_SIZE[1]))
            .build_ui(move |ui| {
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    recording_controls(ui, &restore, false, discard_armed);
                });
            });
        harness.run();
        let rect = |name: &str| harness.get_by_label_contains(name).rect();
        [
            rect(&tr("recorder-stop")),
            rect(&tr("recorder-pause")),
            rect(&tr("recorder-marker-add")),
            rect(&tr("recorder-discard")),
        ]
    }

    #[test]
    fn arming_discard_moves_no_control() {
        let idle = control_rects(None);
        let armed = control_rects(Some(Duration::from_secs(1)));
        assert_eq!(idle, armed, "a control moved or changed its size");
        let [stop, pause, marker, discard] = armed;
        assert!(
            discard.max.x < marker.min.x
                && marker.max.x <= pause.min.x
                && pause.max.x <= stop.min.x,
            "Discard sits on the far side of Pause, away from Stop"
        );
    }

    #[test]
    fn a_recording_without_pictures_is_removed_after_a_failure() {
        let dir = std::env::temp_dir().join(format!("ct-app-recorder-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // The app sets the process-wide UI language: English, like the other tests, not
        // the system's (a switch would change label widths under a parallel test).
        let settings = crate::settings::Settings {
            language: Some(ct_i18n::Language::English),
            ..Default::default()
        };
        let mut app = EditorApp::new(&Context::default(), settings, None, None);
        let failure = |frames| RecorderError::Interrupted {
            frames,
            error: Box::new(std::io::Error::other("disk full").into()),
        };
        for (name, frames) in [("empty", 0), ("partial", 25)] {
            let path = dir.join(format!("{name}.mkv"));
            let cursor = path.with_extension(ct_brand::CURSOR_EXT);
            let webcam = webcam_path(&path);
            std::fs::write(&path, b"header").unwrap();
            std::fs::write(&cursor, b"").unwrap();
            std::fs::write(&webcam, b"header").unwrap();
            let files = RecordedFiles {
                video: path.clone(),
                cursor: cursor.clone(),
                webcam: Some(webcam.clone()),
            };
            report_failure(&mut app, failure(frames), files);
            let notice = app.state.notice.take().expect("a notice");
            assert!(notice.is_error);
            assert!(notice.text.contains("disk full"), "{}", notice.text);
            let kept = frames > 0;
            assert_eq!(path.exists(), kept, "{name}");
            assert_eq!(cursor.exists(), kept, "{name}");
            assert_eq!(webcam.exists(), kept, "{name}");
            assert_eq!(
                notice.text.contains(&path.display().to_string()),
                kept,
                "only a partial recording is offered: {}",
                notice.text
            );
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
