//! Explicit session sharing and exact input/output grants. No command handlers.
use crate::ui::direction::ShowMirrored as _;
use std::path::PathBuf;

use super::files::fixed_video::PROFILES as FIXED_VIDEO_PROFILES;
use super::protocol::ExportGrantProfile;
use crate::{EditorApp, export_presets::Format};
use ct_i18n::tr;
use egui::{Context, Id, RichText, Ui};

#[path = "panel/effect_review.rs"]
mod effect_review;

#[path = "panel/lut.rs"]
mod lut;

#[derive(Default)]
pub struct State {
    pub open: bool,
    pub reveal_secret: bool,
}

#[derive(Default)]
struct Intent {
    enable: bool,
    disable: bool,
    choose_project: bool,
    choose_media: bool,
    choose_lut: bool,
    approve_lut: bool,
    cancel_lut: bool,
    choose_color_effect: bool,
    approve_color_effect: bool,
    cancel_color_effect: bool,
    approve_input: bool,
    cancel_input: bool,
    save: bool,
    export: bool,
    html_export: bool,
    scorm_preview_export: bool,
    frame_png: bool,
    audio_wav: bool,
    audio_m4a: bool,
    audio_mp3: bool,
    audio_flac: bool,
    animated_gif: bool,
    software_webm: bool,
    software_mkv: bool,
    fixed_video: Option<(ExportGrantProfile, Format)>,
    cancel: bool,
    close: bool,
    #[cfg(windows)]
    recording_region: bool,
    #[cfg(windows)]
    recording_directory: bool,
    #[cfg(windows)]
    recording_approve: bool,
    #[cfg(windows)]
    recording_cancel: bool,
}

fn content(ui: &mut Ui, app: &mut EditorApp, text: &str) {
    let response = ui.add(egui::Label::new(text).wrap());
    if ui.is_rect_visible(response.rect) && app.fonts.needs_cjk_for_text(text) {
        app.fonts
            .ensure_cjk(ui.ctx(), app.settings.effective_language());
    }
}

pub fn show_window(app: &mut EditorApp, ctx: &Context) {
    show_window_with_fixed_video_picker(app, ctx, |format, name| {
        let extension = format.extension();
        rfd::FileDialog::new()
            .set_title(tr(format.label_id()))
            .add_filter(extension.to_ascii_uppercase(), &[extension])
            .set_file_name(format!("{name}.{extension}"))
            .save_file()
    });
}

fn show_window_with_fixed_video_picker(
    app: &mut EditorApp,
    ctx: &Context,
    pick_fixed_video: impl FnOnce(Format, &str) -> Option<PathBuf>,
) {
    #[cfg(windows)]
    if app.is_recorder_open() {
        return;
    }
    let mut state = std::mem::take(&mut app.automation.panel);
    if !state.open {
        state.reveal_secret = false;
        app.automation.panel = state;
        return;
    }
    let view = app.automation.view();
    if !view.enabled {
        state.reveal_secret = false;
    }
    let mut open = state.open;
    let mut intent = Intent::default();
    egui::Window::new(tr("automation-title"))
        .id(Id::new("local_automation"))
        .open(&mut open)
        .collapsible(false)
        .default_width(540.0)
        .show_mirrored(ctx, |ui| {
            egui::ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 160.0).max(180.0))
                .show(ui, |ui| {
                    let status = if view.retiring {
                        "automation-retiring"
                    } else if view.connected {
                        "automation-connected"
                    } else if view.enabled {
                        "automation-waiting"
                    } else {
                        "automation-off"
                    };
                    ui.label(RichText::new(tr(status)).strong());
                    ui.label(tr("automation-session-help"));
                    ui.add_space(8.0);
                    if view.enabled {
                        intent.disable = ui.button(tr("automation-disable")).clicked();
                    } else {
                        intent.enable = ui
                            .add_enabled(!view.retiring, egui::Button::new(tr("automation-share")))
                            .clicked();
                    }
                    if let Some(endpoint) = &view.endpoint {
                        ui.separator();
                        ui.label(tr("automation-connection"));
                        content(ui, app, endpoint);
                        if ui.button(tr("automation-copy-connection")).clicked() {
                            ctx.copy_text(endpoint.clone());
                        }
                    }
                    if view.enabled {
                        ui.label(tr("automation-secret"));
                        if state.reveal_secret {
                            if let Some(secret) = app.automation.credential_secret() {
                                // Only this explicit reveal path exposes the value to widgets.
                                ui.monospace(secret);
                            }
                        } else {
                            ui.label(tr("automation-secret-hidden"));
                        }
                        ui.horizontal(|ui| {
                            let label = if state.reveal_secret {
                                "automation-hide"
                            } else {
                                "automation-reveal"
                            };
                            if ui.button(tr(label)).clicked() {
                                state.reveal_secret = !state.reveal_secret;
                            }
                            if ui.button(tr("automation-copy-secret")).clicked()
                                && let Some(secret) = app.automation.credential_secret()
                            {
                                ctx.copy_text(secret.to_owned());
                            }
                        });
                        ui.small(tr("automation-secret-help"));
                    }
                    ui.separator();
                    ui.label(RichText::new(tr("automation-inputs")).strong());
                    ui.small(tr("automation-input-help"));
                    ui.small(tr("automation-project-dirty-help"));
                    ui.label(tr("automation-project-input"));
                    if let Some(path) = &view.project_input {
                        content(ui, app, path);
                    } else {
                        ui.label(tr("automation-no-input"));
                    }
                    intent.choose_project = ui
                        .add_enabled(
                            view.enabled && !view.retiring,
                            egui::Button::new(tr("automation-choose-project")),
                        )
                        .clicked();
                    ui.label(tr("automation-media-input"));
                    if let Some(paths) = &view.media_input {
                        content(ui, app, paths);
                    } else {
                        ui.label(tr("automation-no-input"));
                    }
                    intent.choose_media = ui
                        .add_enabled(
                            view.enabled && !view.retiring,
                            egui::Button::new(tr("automation-choose-media")),
                        )
                        .clicked();
                    if let Some(pending) = &view.pending_input {
                        ui.separator();
                        ui.label(RichText::new(tr("automation-pending-input")).strong());
                        content(ui, app, &pending.title);
                        ui.small(tr("automation-pending-help"));
                        ui.small(tr("automation-input-lifetime"));
                        egui::ScrollArea::vertical()
                            .id_salt("automation_input_files")
                            .max_height(180.0)
                            .show(ui, |ui| {
                                for path in &pending.paths {
                                    content(ui, app, path);
                                }
                            });
                        if let Some(error) = &pending.error {
                            ui.label(RichText::new(tr("automation-error")).strong());
                            content(ui, app, error);
                        }
                        intent.approve_input = ui
                            .add_enabled(
                                view.enabled && !view.retiring && pending.error.is_none(),
                                egui::Button::new(tr("automation-approve-input")),
                            )
                            .clicked();
                        intent.cancel_input = ui.button(tr("automation-cancel-input")).clicked();
                    }
                    ui.separator();
                    lut::show(ui, app, &view, &mut intent);
                    effect_review::show(ui, app, &view, &mut intent);
                    ui.label(RichText::new(tr("automation-targets")).strong());
                    ui.small(tr("automation-grant-help"));
                    ui.label(tr("automation-save-target"));
                    if let Some(path) = &view.save_destination {
                        content(ui, app, path);
                    } else {
                        ui.label(tr("automation-no-target"));
                    }
                    intent.save = ui
                        .add_enabled(
                            view.enabled && !view.retiring,
                            egui::Button::new(tr("automation-grant-save")),
                        )
                        .clicked();
                    ui.label(tr("export-title"));
                    if let Some(path) = &view.export_destination {
                        content(ui, app, path);
                    } else {
                        ui.label(tr("automation-no-target"));
                    }
                    intent.export = ui
                        .add_enabled(
                            view.enabled && !view.retiring,
                            egui::Button::new(tr("automation-grant-export")),
                        )
                        .clicked();
                    intent.html_export = ui
                        .add_enabled(
                            view.enabled && !view.retiring,
                            egui::Button::new(tr("automation-grant-html")),
                        )
                        .clicked();
                    intent.scorm_preview_export = ui
                        .add_enabled(
                            view.enabled && !view.retiring,
                            egui::Button::new(tr("automation-grant-scorm-preview")),
                        )
                        .clicked();
                    intent.frame_png = ui
                        .add_enabled(
                            view.enabled && !view.retiring,
                            egui::Button::new(tr("automation-grant-frame-png")),
                        )
                        .clicked();
                    intent.audio_wav = ui
                        .add_enabled(
                            view.enabled && !view.retiring,
                            egui::Button::new(tr("automation-grant-audio-wav")),
                        )
                        .on_hover_text(tr("automation-audio-wav-profile"))
                        .clicked();
                    intent.audio_flac = ui
                        .add_enabled(
                            view.enabled && !view.retiring,
                            egui::Button::new(tr("automation-grant-audio-flac")),
                        )
                        .clicked();
                    intent.animated_gif = ui
                        .add_enabled(
                            view.enabled && !view.retiring,
                            egui::Button::new(tr("automation-grant-animated-gif")),
                        )
                        .on_hover_text(tr("automation-animated-gif-profile"))
                        .clicked();
                    intent.audio_m4a = ui
                        .add_enabled(
                            view.enabled && !view.retiring,
                            egui::Button::new(tr("automation-grant-audio-m4a")),
                        )
                        .on_hover_text(tr("automation-audio-m4a-profile"))
                        .clicked();
                    intent.audio_mp3 = ui
                        .add_enabled(
                            view.enabled && !view.retiring,
                            egui::Button::new(tr("automation-grant-audio-mp3")),
                        )
                        .on_hover_text(tr("automation-audio-mp3-profile"))
                        .clicked();
                    intent.software_webm = ui
                        .add_enabled(
                            view.enabled && !view.retiring,
                            egui::Button::new(tr("automation-grant-software-webm")),
                        )
                        .on_hover_text(tr("automation-software-webm-profile"))
                        .clicked();
                    intent.software_mkv = ui
                        .add_enabled(
                            view.enabled && !view.retiring,
                            egui::Button::new(tr("automation-grant-software-mkv")),
                        )
                        .on_hover_text(tr("automation-software-mkv-profile"))
                        .clicked();
                    let can_grant = view.enabled && !view.retiring;
                    ui.add_enabled_ui(can_grant, |ui| {
                        ui.menu_button(tr("automation-grant-fixed-video"), |ui| {
                            if !can_grant {
                                ui.close();
                                return;
                            }
                            for (profile, format) in FIXED_VIDEO_PROFILES {
                                if ui.button(tr(format.label_id())).clicked() {
                                    intent.fixed_video = Some((profile, format));
                                    ui.close();
                                }
                            }
                        });
                    });
                    let profile = match view.export_profile {
                        Some(super::protocol::ExportGrantProfile::SoftwareMkv) => {
                            "automation-software-mkv-profile"
                        }
                        Some(super::protocol::ExportGrantProfile::SoftwareWebm) => {
                            "automation-software-webm-profile"
                        }
                        Some(super::protocol::ExportGrantProfile::AudioFlac) => {
                            "automation-audio-flac-profile"
                        }
                        Some(super::protocol::ExportGrantProfile::AnimatedGif) => {
                            "automation-animated-gif-profile"
                        }
                        Some(super::protocol::ExportGrantProfile::AudioM4a) => {
                            "automation-audio-m4a-profile"
                        }
                        Some(super::protocol::ExportGrantProfile::AudioMp3) => {
                            "automation-audio-mp3-profile"
                        }
                        Some(super::protocol::ExportGrantProfile::AudioWav) => {
                            "automation-audio-wav-profile"
                        }
                        Some(super::protocol::ExportGrantProfile::FramePng) => {
                            "automation-frame-png-profile"
                        }
                        Some(super::protocol::ExportGrantProfile::Scorm12Preview) => {
                            "automation-scorm-preview-profile"
                        }
                        Some(super::protocol::ExportGrantProfile::OfflineHtml) => {
                            "automation-html-profile"
                        }
                        _ => "automation-export-profile",
                    };
                    if let Some((_, format)) = FIXED_VIDEO_PROFILES
                        .into_iter()
                        .find(|(profile, _)| Some(*profile) == view.export_profile)
                    {
                        ui.small(ct_i18n::tr!(
                            "automation-fixed-video-profile",
                            format = tr(format.label_id())
                        ));
                    } else {
                        ui.small(tr(profile));
                    }
                    #[cfg(windows)]
                    {
                        use super::protocol::RecordingState;
                        ui.separator();
                        ui.label(RichText::new(tr("automation-recording-title")).strong());
                        ui.small(tr("automation-recording-help"));
                        ui.small(tr("automation-recording-lifetime"));
                        ui.label(tr("automation-recording-region"));
                        if let Some(region) = &view.recording_region {
                            content(ui, app, region);
                        } else {
                            ui.label(tr("automation-recording-none"));
                        }
                        let can_configure =
                            view.enabled && !view.retiring && view.recording_can_configure;
                        intent.recording_region = ui
                            .add_enabled(
                                can_configure,
                                egui::Button::new(tr("automation-recording-choose-region")),
                            )
                            .clicked();
                        ui.label(tr("automation-recording-directory"));
                        if let Some(directory) = &view.recording_directory {
                            content(ui, app, directory);
                        } else {
                            ui.label(tr("automation-recording-none"));
                        }
                        intent.recording_directory = ui
                            .add_enabled(
                                can_configure,
                                egui::Button::new(tr("automation-recording-choose-directory")),
                            )
                            .clicked();
                        ui.small(tr("automation-recording-managed"));
                        if view.recording_approved {
                            ui.label(RichText::new(tr("automation-recording-approved")).strong());
                        }
                        ui.horizontal_wrapped(|ui| {
                            intent.recording_approve = ui
                                .add_enabled(
                                    can_configure
                                        && !view.recording_approved
                                        && view.recording_region.is_some()
                                        && view.recording_directory.is_some(),
                                    egui::Button::new(tr("automation-recording-approve")),
                                )
                                .clicked();
                            intent.recording_cancel = ui
                                .add_enabled(
                                    can_configure
                                        && (view.recording_approved
                                            || view.recording_region.is_some()
                                            || view.recording_directory.is_some()),
                                    egui::Button::new(tr("automation-recording-cancel")),
                                )
                                .clicked();
                        });
                        if let Some(recording) = &view.recording_state {
                            let key = match recording {
                                RecordingState::Queued => "automation-recording-queued",
                                RecordingState::Countdown => "automation-recording-countdown",
                                RecordingState::Starting => "automation-recording-starting",
                                RecordingState::Recording => "automation-recording-recording",
                                RecordingState::Paused => "automation-recording-paused",
                                RecordingState::Retiring => "automation-recording-retiring",
                                RecordingState::Importing => "automation-recording-importing",
                                RecordingState::Completed => "automation-recording-completed",
                                RecordingState::Failed => "automation-recording-failed",
                                RecordingState::Recoverable => "automation-recording-recoverable",
                                RecordingState::Cancelled => "automation-recording-cancelled",
                            };
                            ui.label(RichText::new(tr(key)).strong());
                        }
                    }
                    if let Some(command) = &view.last_command {
                        ui.separator();
                        ui.label(tr("automation-last-command"));
                        content(ui, app, command);
                    }
                    if let Some(job) = &view.last_job {
                        ui.label(tr("automation-job"));
                        content(ui, app, job);
                        intent.cancel = ui
                            .add_enabled(
                                view.enabled && !view.retiring,
                                egui::Button::new(tr("automation-cancel-job")),
                            )
                            .clicked();
                    }
                    if let Some(error) = &view.error {
                        ui.separator();
                        ui.label(RichText::new(tr("automation-error")).strong());
                        content(ui, app, error);
                    }
                });
            // Keep the explicit close control reachable while the grant list scrolls.
            ui.separator();
            intent.close = ui.button(tr("automation-close")).clicked();
        });
    state.open = open && !intent.close;
    if !state.open || intent.disable {
        state.reveal_secret = false;
    }
    app.automation.panel = state;
    // Runtime owns validation, source identity, grants, jobs and retirement.
    if intent.disable {
        super::disable(app);
    } else if intent.enable {
        super::enable(app, ctx);
    }
    if intent.choose_project
        && let Some(path) = rfd::FileDialog::new()
            .set_title(tr("automation-choose-project"))
            .add_filter("Cinetake", &[ct_brand::PROJECT_EXT])
            .pick_file()
    {
        super::choose_project(app, path);
    }
    if intent.choose_media
        && let Some(paths) = rfd::FileDialog::new()
            .set_title(tr("automation-choose-media"))
            .add_filter(
                tr("dialog-filter-media"),
                crate::media_library::MEDIA_EXTENSIONS,
            )
            .pick_files()
    {
        super::choose_media(app, paths);
    }
    if intent.cancel_input {
        super::cancel_input(app);
    } else if intent.approve_input {
        super::approve_input(app);
    }
    if intent.choose_lut {
        if let Some(path) = rfd::FileDialog::new()
            .set_title(tr("automation-choose-lut"))
            .add_filter(tr("fx-lut-filter"), &["cube"])
            .pick_file()
        {
            super::choose_lut(app, path);
        } else {
            super::cancel_lut(app);
        }
    }
    if intent.cancel_lut || !open || intent.close {
        super::cancel_lut(app);
    } else if intent.approve_lut {
        super::approve_lut(app);
    }
    if intent.choose_color_effect {
        if let Some(path) = rfd::FileDialog::new()
            .set_title(tr("automation-choose-color-effect"))
            .add_filter(tr("custom-color-title"), &["ctfx"])
            .pick_file()
        {
            super::choose_color_effect(app, path);
        } else {
            super::cancel_color_effect(app);
        }
    }
    if intent.cancel_color_effect || !open || intent.close {
        super::cancel_color_effect(app);
    } else if intent.approve_color_effect {
        super::approve_color_effect(app);
    }
    if intent.save
        && let Some(path) = rfd::FileDialog::new()
            .set_title(tr("automation-grant-save"))
            .add_filter("Cinetake", &[ct_brand::PROJECT_EXT])
            .set_file_name(format!("{}.{}", app.doc.name(), ct_brand::PROJECT_EXT))
            .save_file()
    {
        super::grant_save(app, path);
    }
    if intent.export
        && let Some(path) = rfd::FileDialog::new()
            .set_title(tr("automation-grant-export"))
            .add_filter("MP4", &["mp4"])
            .set_file_name(format!("{}.mp4", app.doc.name()))
            .save_file()
    {
        super::grant_export(app, path);
    }
    if intent.html_export
        && let Some(path) = rfd::FileDialog::new()
            .set_title(tr("automation-grant-html"))
            .add_filter("ZIP", &["zip"])
            .set_file_name(format!("{}.zip", app.doc.name()))
            .save_file()
    {
        super::grant_html_export(app, path);
    }
    if intent.scorm_preview_export
        && let Some(path) = rfd::FileDialog::new()
            .set_title(tr("automation-grant-scorm-preview"))
            .add_filter("ZIP", &["zip"])
            .set_file_name(format!("{}-scorm-preview.zip", app.doc.name()))
            .save_file()
    {
        super::grant_scorm_preview_export(app, path);
    }
    if intent.audio_flac
        && let Some(path) = rfd::FileDialog::new()
            .set_title(tr("automation-grant-audio-flac"))
            .add_filter("FLAC", &["flac"])
            .set_file_name(format!("{}.flac", app.doc.name()))
            .save_file()
    {
        super::grant_audio_flac(app, path);
    }
    if intent.software_mkv
        && let Some(path) = rfd::FileDialog::new()
            .set_title(tr("automation-grant-software-mkv"))
            .add_filter("Matroska", &["mkv"])
            .set_file_name(format!("{}.mkv", app.doc.name()))
            .save_file()
    {
        super::grant_software_mkv(app, path);
    }
    if intent.frame_png
        && let Some(path) = rfd::FileDialog::new()
            .set_title(tr("automation-grant-frame-png"))
            .add_filter("PNG", &["png"])
            .set_file_name(format!("{}.png", app.doc.name()))
            .save_file()
    {
        super::grant_frame_png(app, path);
    }
    if intent.audio_wav
        && let Some(path) = rfd::FileDialog::new()
            .set_title(tr("automation-grant-audio-wav"))
            .add_filter("WAV", &["wav"])
            .set_file_name(format!("{}.wav", app.doc.name()))
            .save_file()
    {
        super::grant_audio_wav(app, path);
    }
    if intent.animated_gif
        && let Some(path) = rfd::FileDialog::new()
            .set_title(tr("automation-grant-animated-gif"))
            .add_filter("GIF", &["gif"])
            .set_file_name(format!("{}.gif", app.doc.name()))
            .save_file()
    {
        super::grant_animated_gif(app, path);
    }
    if intent.audio_m4a
        && let Some(path) = rfd::FileDialog::new()
            .set_title(tr("automation-grant-audio-m4a"))
            .add_filter("M4A", &["m4a"])
            .set_file_name(format!("{}.m4a", app.doc.name()))
            .save_file()
    {
        super::grant_audio_m4a(app, path);
    }
    if intent.audio_mp3
        && let Some(path) = rfd::FileDialog::new()
            .set_title(tr("automation-grant-audio-mp3"))
            .add_filter("MP3", &["mp3"])
            .set_file_name(format!("{}.mp3", app.doc.name()))
            .save_file()
    {
        super::grant_audio_mp3(app, path);
    }
    if intent.software_webm
        && let Some(path) = rfd::FileDialog::new()
            .set_title(tr("automation-grant-software-webm"))
            .add_filter("WebM", &["webm"])
            .set_file_name(format!("{}.webm", app.doc.name()))
            .save_file()
    {
        super::grant_software_webm(app, path);
    }
    if app.automation.panel.open
        && !intent.disable
        && let Some((profile, format)) = intent.fixed_video
        && let Some(path) = pick_fixed_video(format, &app.doc.name())
    {
        super::grant_fixed_video(app, path, profile);
    }
    #[cfg(windows)]
    if !intent.disable {
        if intent.recording_region {
            super::choose_recording_region(app, ctx);
        }
        if intent.recording_directory
            && let Some(path) = rfd::FileDialog::new()
                .set_title(tr("automation-recording-choose-directory"))
                .pick_folder()
        {
            super::choose_recording_directory(app, path);
        }
        if intent.recording_cancel {
            super::cancel_recording_approval(app);
        } else if intent.recording_approve {
            super::approve_recording(app);
        }
    }
    if intent.cancel {
        super::cancel_job(app);
    }
}

#[cfg(all(test, windows))]
#[path = "panel/tests/audio_wav.rs"]
mod audio_wav_tests;
#[cfg(all(test, windows))]
#[path = "panel/tests/frame_png.rs"]
mod frame_png_tests;

#[cfg(all(test, windows))]
#[path = "panel/tests/audio_flac.rs"]
mod audio_flac_tests;

#[cfg(all(test, windows))]
#[path = "panel/tests/animated_gif.rs"]
mod animated_gif_tests;

#[cfg(all(test, windows))]
#[path = "panel/tests/compressed_audio.rs"]
mod compressed_audio_tests;

#[cfg(all(test, windows))]
#[path = "panel/tests/software_webm.rs"]
mod software_webm_tests;

#[cfg(all(test, windows))]
#[path = "panel/tests/software_mkv.rs"]
mod software_mkv_tests;

#[cfg(all(test, windows))]
#[path = "panel/tests/fixed_video.rs"]
mod fixed_video_tests;
