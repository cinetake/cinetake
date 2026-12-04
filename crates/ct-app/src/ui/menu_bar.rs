//! Main menu.

use ct_i18n::{Language, tr};
use egui::{Frame, Margin, Panel, RichText};

use crate::actions::Action;
use crate::app::EditorApp;
use crate::theme::Palette;
use crate::ui::widgets::{action_menu_item, action_menu_toggle};
pub mod commands;
mod hover;

pub fn show(ui: &mut egui::Ui, app: &mut EditorApp) {
    let palette = Palette::of(ui);
    Panel::top("menu_bar")
        .frame(
            Frame::new()
                .fill(palette.panel)
                .inner_margin(Margin::symmetric(6, 2)),
        )
        .show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                // Right to left, the menu titles start at the right edge.
                if crate::ui::direction::is_rtl(ui.ctx()) {
                    ui.with_layout(crate::ui::direction::leading(ui), |ui| main_menus(ui, app));
                } else {
                    main_menus(ui, app);
                }
            });
        });
}

fn main_menus(ui: &mut egui::Ui, app: &mut EditorApp) {
    hover::show(
        ui,
        &[
            "menu-file",
            "menu-edit",
            "menu-view",
            "menu-clip",
            "menu-export",
            "menu-help",
        ],
        |index, ui| match index {
            0 => file_menu(ui, app),
            1 => edit_menu(ui, app),
            2 => view_menu(ui, app),
            3 => clip_menu(ui, app),
            4 => {
                action_menu_item(ui, app, Action::Export);
                action_menu_item(ui, app, Action::BatchExport);
                action_menu_item(ui, app, Action::ExportFrame);
                action_menu_item(ui, app, Action::ExportScenePackage);
            }
            5 => {
                action_menu_item(ui, app, Action::CommandPalette);
                ui.separator();
                #[cfg(windows)]
                action_menu_item(ui, app, Action::CheckForUpdates);
                action_menu_item(ui, app, Action::About);
            }
            _ => unreachable!("fixed main menu index"),
        },
    );
}

fn file_menu(ui: &mut egui::Ui, app: &mut EditorApp) {
    action_menu_item(ui, app, Action::NewProject);
    action_menu_item(ui, app, Action::OpenProject);
    ui.menu_button(tr("menu-recent-projects"), |ui| {
        if app.settings.recent_projects.is_empty() {
            ui.label(RichText::new(tr("menu-no-recent")).weak());
        }
        for path in app.settings.recent_projects.clone() {
            let name = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            let command = commands::RecentProject::new(path.clone());
            let exists = command.enabled(app);
            let response = ui
                .add_enabled(exists, egui::Button::new(name))
                .on_hover_text(path.display().to_string())
                .on_disabled_hover_text(path.display().to_string());
            if response.clicked() {
                command.execute(app);
                ui.close();
            }
        }
    });
    ui.separator();
    action_menu_item(ui, app, Action::SaveProject);
    action_menu_item(ui, app, Action::SaveProjectAs);
    action_menu_item(ui, app, Action::ProjectTheme);
    action_menu_item(ui, app, Action::ProjectFormat);
    action_menu_item(ui, app, Action::PackProject);
    action_menu_item(ui, app, Action::UnpackProject);
    ui.separator();
    action_menu_item(ui, app, Action::ImportMedia);
    action_menu_item(ui, app, Action::ImportImageSequence);
    action_menu_item(ui, app, Action::ImportSvg);
    action_menu_item(ui, app, Action::ImportLottie);
    action_menu_item(ui, app, Action::ImportShotlist);
    // A development feature until the project file stores where its media came from.
    if crate::scene_package::project::enabled() {
        action_menu_item(ui, app, Action::ImportProjectPackage);
    }
    action_menu_item(ui, app, Action::GuidedTakes);
    action_menu_item(ui, app, Action::CreateScreenshotTutorial);
    action_menu_item(ui, app, Action::RemoveUnusedMedia);
    action_menu_item(ui, app, Action::Record);
    action_menu_item(ui, app, Action::SelectRecordingRegion);
    action_menu_item(ui, app, Action::RecoverRecordings);
    action_menu_item(ui, app, Action::Export);
    ui.separator();
    action_menu_item(ui, app, Action::Preferences);
    action_menu_item(ui, app, Action::BackgroundRemovalModel);
    ui.separator();
    action_menu_item(ui, app, Action::Quit);
}

fn edit_menu(ui: &mut egui::Ui, app: &mut EditorApp) {
    action_menu_item(ui, app, Action::Undo);
    action_menu_item(ui, app, Action::Redo);
    ui.separator();
    action_menu_item(ui, app, Action::Cut);
    action_menu_item(ui, app, Action::Copy);
    action_menu_item(ui, app, Action::Paste);
    action_menu_item(ui, app, Action::Duplicate);
    action_menu_item(ui, app, Action::Delete);
    action_menu_item(ui, app, Action::RippleDelete);
    ui.separator();
    action_menu_item(ui, app, Action::SelectAll);
}

fn view_menu(ui: &mut egui::Ui, app: &mut EditorApp) {
    let show_tools = app.settings.show_tools;
    let show_properties = app.settings.show_properties;
    action_menu_toggle(ui, app, Action::ToggleTools, Some(show_tools));
    action_menu_toggle(ui, app, Action::ToggleProperties, Some(show_properties));
    action_menu_item(ui, app, Action::ToggleTheme);
    let fullscreen = app.state.fullscreen_preview.is_open();
    action_menu_toggle(ui, app, Action::FullscreenPreview, Some(fullscreen));
    ui.separator();
    action_menu_item(ui, app, Action::TimelineZoomIn);
    action_menu_item(ui, app, Action::TimelineZoomOut);
    action_menu_item(ui, app, Action::TimelineZoomFit);
    ui.separator();
    action_menu_item(ui, app, Action::CommandPalette);
    ui.separator();
    ui.menu_button(
        format!(
            "{}  {}",
            egui_phosphor::regular::TRANSLATE,
            tr("menu-language")
        ),
        |ui| language_menu(ui, app),
    );
}

fn clip_menu(ui: &mut egui::Ui, app: &mut EditorApp) {
    action_menu_item(ui, app, Action::GroupSelection);
    action_menu_item(ui, app, Action::OpenGroup);
    action_menu_item(ui, app, Action::Ungroup);
    action_menu_item(ui, app, Action::LinkSelection);
    action_menu_item(ui, app, Action::UnlinkSelection);
    ui.separator();
    action_menu_item(ui, app, Action::Split);
    action_menu_item(ui, app, Action::FreezeFrame);
    action_menu_item(ui, app, Action::HoldFirstFrame);
    action_menu_item(ui, app, Action::HoldLastFrame);
    ui.separator();
    action_menu_item(ui, app, Action::SpeedUp);
    action_menu_item(ui, app, Action::SlowDown);
    action_menu_item(ui, app, Action::NormalSpeed);
    ui.separator();
    action_menu_item(ui, app, Action::AddMarker);
    action_menu_item(ui, app, Action::AddClipMarker);
    action_menu_item(ui, app, Action::ManageMarkers);
    action_menu_item(ui, app, Action::AddTrack);
    action_menu_item(ui, app, Action::TrackSettings);
    ui.separator();
    action_menu_item(ui, app, Action::PlayPause);
    action_menu_item(ui, app, Action::GotoStart);
    action_menu_item(ui, app, Action::GotoEnd);
    action_menu_item(ui, app, Action::PrevFrame);
    action_menu_item(ui, app, Action::NextFrame);
    action_menu_item(ui, app, Action::PrevEditPoint);
    action_menu_item(ui, app, Action::NextEditPoint);
    action_menu_item(ui, app, Action::PrevMarker);
    action_menu_item(ui, app, Action::NextMarker);
    action_menu_item(ui, app, Action::GoToTime);
    let looping = app.state.timeline.loop_playback;
    action_menu_toggle(ui, app, Action::LoopPlayback, Some(looping));
    ui.separator();
    action_menu_item(ui, app, Action::MarkIn);
    action_menu_item(ui, app, Action::MarkOut);
    action_menu_item(ui, app, Action::NudgeLeft);
    action_menu_item(ui, app, Action::NudgeRight);
    let snapping = app.state.timeline.snapping;
    action_menu_toggle(ui, app, Action::ToggleSnapping, Some(snapping));
}

/// Language list: "system default" plus every language under its native name.
pub fn language_menu(ui: &mut egui::Ui, app: &mut EditorApp) {
    let ctx = ui.ctx().clone();
    // Native names include CJK scripts.
    app.fonts
        .ensure_cjk(&ctx, app.settings.effective_language());
    let current = app.settings.language;
    let system = Language::detect_system();
    let system_label = ct_i18n::tr!("language-system", language = system.native_name());
    if ui.radio(current.is_none(), system_label).clicked() {
        commands::Command::Language(None).execute(app, &ctx);
        ui.close();
    }
    ui.separator();
    for language in Language::ALL {
        if ui
            .radio(current == Some(language), language.native_name())
            .clicked()
        {
            commands::Command::Language(Some(language)).execute(app, &ctx);
            ui.close();
        }
    }
}
