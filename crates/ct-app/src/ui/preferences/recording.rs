use crate::ui::direction::GridExt as _;
use crate::ui::widgets::ComboBoxExt as _;
use crate::{
    preferences::{Devices, camera_display_name},
    settings::{CameraSize, RecordingDefaults, RecordingSource},
    ui::widgets::accessible_name,
};
use ct_i18n::tr;
use egui::{ComboBox, Ui};
use std::borrow::Cow;

pub(super) fn show(ui: &mut Ui, defaults: &mut RecordingDefaults, devices: &Devices) {
    ui.label(tr("prefs-recording-help"));
    egui::Grid::new("prefs_recording_grid")
        .num_columns(2)
        .spacing([16.0, 8.0])
        .show_in_direction(ui, |ui| {
            crate::ui::direction::cells(
                ui,
                |ui| {
                    ui.label(tr("prefs-source"));
                },
                |ui| {
                    let label = |value| {
                        tr(match value {
                            RecordingSource::Display => "source-display",
                            RecordingSource::Window => "source-window",
                            RecordingSource::Region => "source-region",
                        })
                    };
                    let combo = ComboBox::from_id_salt("prefs_source")
                        .selected_text(label(defaults.source))
                        .show_choices(ui, |ui| {
                            for source in [
                                RecordingSource::Display,
                                RecordingSource::Window,
                                RecordingSource::Region,
                            ] {
                                ui.selectable_value(&mut defaults.source, source, label(source));
                            }
                        });
                    accessible_name(&combo.response, &tr("prefs-source"));
                },
            );
            crate::ui::direction::cells(
                ui,
                |ui| {
                    ui.label(tr("prefs-monitor"));
                },
                |ui| {
                    let monitors = &devices.monitors;
                    if let Some(saved) = defaults.monitor.as_deref()
                        && let Some(index) = crate::preferences::resolve_monitor(
                            saved,
                            monitors
                                .iter()
                                .map(|(id, name)| (id.as_str(), name.as_str())),
                        )
                        && saved != monitors[index].0
                    {
                        defaults.monitor = Some(monitors[index].0.clone());
                    }
                    device(
                        ui,
                        "prefs-monitor",
                        &mut defaults.monitor,
                        defaults.source != RecordingSource::Window,
                        monitors.iter().map(|(id, name)| {
                            (
                                id,
                                crate::preferences::monitor_label(
                                    name,
                                    id,
                                    monitors.iter().any(|(other_id, other_name)| {
                                        other_id != id && other_name == name
                                    }),
                                ),
                            )
                        }),
                    );
                },
            );
            if defaults.source == RecordingSource::Window {
                ui.label(tr("prefs-window-fresh"));
                ui.end_row();
            }
            if defaults.source == RecordingSource::Region {
                for (index, key) in [
                    "prefs-region-x",
                    "prefs-region-y",
                    "prefs-region-width",
                    "prefs-region-height",
                ]
                .into_iter()
                .enumerate()
                {
                    crate::ui::direction::cells(
                        ui,
                        |ui| {
                            ui.label(tr(key));
                        },
                        |ui| {
                            let response = ui.add(
                                egui::DragValue::new(&mut defaults.region[index])
                                    .range(if index < 2 { 0..=16384 } else { 1..=16384 }),
                            );
                            accessible_name(&response, &tr(key));
                        },
                    );
                }
            }
            crate::ui::direction::cells(
                ui,
                |ui| {
                    ui.label(tr("recorder-fps"));
                },
                |ui| {
                    ui.horizontal(|ui| {
                        for fps in RecordingDefaults::FRAME_RATES {
                            ui.selectable_value(&mut defaults.fps, fps, fps.to_string());
                        }
                    });
                },
            );
            if defaults.fps == ct_capture::HIGH_OUTPUT_FPS {
                crate::ui::direction::cells(
                    ui,
                    |ui| {
                        ui.label("");
                    },
                    |ui| {
                        ui.small(tr("recorder-fps-output-help"));
                    },
                );
            }
            ui.checkbox(&mut defaults.microphone, tr("recorder-mic"));
            device(
                ui,
                "prefs-microphone-device",
                &mut defaults.microphone_name,
                defaults.microphone,
                devices
                    .microphones
                    .iter()
                    .map(|name| (name, Cow::from(name.as_str()))),
            );
            ui.end_row();
            ui.checkbox(&mut defaults.camera, tr("recorder-camera"));
            device(
                ui,
                "prefs-camera-device",
                &mut defaults.camera_id,
                defaults.camera,
                devices
                    .cameras
                    .iter()
                    .enumerate()
                    .map(|(index, (id, name))| (id, camera_display_name(id, name, index))),
            );
            ui.end_row();
            crate::ui::direction::cells(
                ui,
                |ui| {
                    ui.label(tr("recorder-webcam-resolution"));
                },
                |ui| {
                    let label = |value| match value {
                        CameraSize::Automatic => tr("recorder-webcam-automatic"),
                        CameraSize::DeviceDefault => tr("recorder-webcam-default"),
                        CameraSize::Size { width, height } => format!("{width} × {height}"),
                    };
                    let combo = ComboBox::from_id_salt("prefs_camera_size")
                        .selected_text(label(defaults.camera_size))
                        .show_choices(ui, |ui| {
                            for size in [
                                CameraSize::Automatic,
                                CameraSize::DeviceDefault,
                                CameraSize::Size {
                                    width: 1280,
                                    height: 720,
                                },
                                CameraSize::Size {
                                    width: 1920,
                                    height: 1080,
                                },
                            ] {
                                ui.selectable_value(&mut defaults.camera_size, size, label(size));
                            }
                            if ui
                                .selectable_label(
                                    matches!(defaults.camera_size, CameraSize::Size { .. }),
                                    tr("prefs-custom-size"),
                                )
                                .clicked()
                                && !matches!(defaults.camera_size, CameraSize::Size { .. })
                            {
                                defaults.camera_size = CameraSize::Size {
                                    width: 1280,
                                    height: 720,
                                };
                            }
                        });
                    accessible_name(&combo.response, &tr("recorder-webcam-resolution"));
                },
            );
            if let CameraSize::Size { width, height } = &mut defaults.camera_size {
                for (key, value) in [
                    ("prefs-camera-width", width),
                    ("prefs-camera-height", height),
                ] {
                    crate::ui::direction::cells(
                        ui,
                        |ui| {
                            ui.label(tr(key));
                        },
                        |ui| {
                            let response = ui.add(egui::DragValue::new(value).range(1..=16384));
                            accessible_name(&response, &tr(key));
                        },
                    );
                }
            }
        });
    ui.checkbox(&mut defaults.system_audio, tr("recorder-system-audio"));
    ui.checkbox(&mut defaults.countdown, tr("recorder-countdown"));
    ui.checkbox(&mut defaults.remote_visible, tr("recorder-remote-visible"));
    if defaults.remote_visible {
        ui.small(tr("recorder-remote-visible-help"));
    }
    ui.checkbox(&mut defaults.hardware, tr("export-hardware"));
    ui.checkbox(&mut defaults.keystrokes, tr("recorder-keystrokes"))
        .on_hover_text(tr("recorder-keystrokes-privacy"));
}

fn device<'a>(
    ui: &mut Ui,
    key: &str,
    selected: &mut Option<String>,
    requested: bool,
    devices: impl Iterator<Item = (&'a String, Cow<'a, str>)>,
) {
    let devices: Vec<_> = devices.collect();
    let text = selected
        .as_ref()
        .map(|id| {
            devices
                .iter()
                .find(|(candidate, _)| *candidate == id)
                .map_or_else(
                    || {
                        if requested {
                            tr("recorder-saved-device-unavailable")
                        } else {
                            "—".into()
                        }
                    },
                    |(_, name)| name.to_string(),
                )
        })
        .unwrap_or_else(|| tr("recorder-default-device"));
    let combo = ComboBox::from_id_salt(key)
        .width(270.0)
        .truncate()
        .selected_text(text)
        .show_choices(ui, |ui| {
            ui.selectable_value(selected, None, tr("recorder-default-device"));
            for (id, name) in devices {
                ui.selectable_value(selected, Some(id.clone()), name.as_ref());
            }
        });
    accessible_name(&combo.response, &tr(key));
}

#[cfg(test)]
mod recording_rate_tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};

    #[test]
    fn actual_preference_grid_selects_five_rates_without_discovering_devices() {
        let devices = Devices::default();
        let mut h = Harness::builder()
            .with_size(egui::vec2(1000.0, 840.0))
            .build_ui_state(
                move |ui, draft: &mut RecordingDefaults| show(ui, draft, &devices),
                RecordingDefaults::default(),
            );
        h.run();
        for fps in [15, 24, 60, 120, 30] {
            h.get_by_label(&fps.to_string()).click();
            h.run();
            assert_eq!(h.state().fps, fps);
            assert!(h.state().valid());
        }
    }
}
