//! Context-dependent commands backed by the same operations as the visible controls.

use ct_i18n::tr;
use ct_model::captions::CaptionFormat;
use ct_model::cursor_edit::{BuiltInCursor, CursorReplacement};
use ct_model::matte::MatteMode;
mod operations;
use egui::Context;
use operations::*;

use crate::app::EditorApp;
use crate::ui::{self, motion_canvas::MotionEdit, tools::Tool};
use crate::ui::{library::LibraryCommand, zoom_pan::ZoomCommand};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextCommand {
    Library(LibraryCommand),
    Zoom(ZoomCommand),
    AddCaption,
    ImportCaptions,
    ExportSrt,
    ExportVtt,
    GenerateKeystrokes,
    DetachAudio,
    ReplaceMedia,
    Shortcuts,
    ProjectProperties,
    DrawPath,
    EditPath,
    EditCorners,
    FinishMotion,
    CursorOriginal,
    CursorArrow,
    CursorRing,
    CursorCrosshair,
    CursorCustom,
    CursorPath,
    CursorDeletePoint,
    CursorStartSegment,
    CursorStraighten,
    CursorReset,
    CursorDone,
    TrackMatte,
    MediaMatte,
    MatteAlpha,
    MatteAlphaInverted,
    MatteLuma,
    MatteLumaInverted,
    ClearMatte,
}

impl ContextCommand {
    pub const ALL: &'static [Self] = &[
        Self::Zoom(ZoomCommand::Open),
        Self::Library(LibraryCommand::SaveComposition),
        Self::Library(LibraryCommand::SaveEffects),
        Self::Library(LibraryCommand::SaveTemplate),
        Self::Library(LibraryCommand::Insert),
        Self::Library(LibraryCommand::ApplyEffects),
        Self::Library(LibraryCommand::NewFromTemplate),
        Self::Library(LibraryCommand::Rename),
        Self::Library(LibraryCommand::Remove),
        Self::Library(LibraryCommand::Refresh),
        Self::Library(LibraryCommand::Cancel),
        Self::Zoom(ZoomCommand::Fit),
        Self::Zoom(ZoomCommand::Remove),
        Self::Zoom(ZoomCommand::Suggest),
        Self::AddCaption,
        Self::ImportCaptions,
        Self::ExportSrt,
        Self::ExportVtt,
        Self::GenerateKeystrokes,
        Self::DetachAudio,
        Self::Shortcuts,
        Self::ProjectProperties,
        Self::DrawPath,
        Self::EditPath,
        Self::EditCorners,
        Self::FinishMotion,
        Self::CursorOriginal,
        Self::CursorArrow,
        Self::CursorRing,
        Self::CursorCrosshair,
        Self::CursorCustom,
        Self::CursorPath,
        Self::CursorDeletePoint,
        Self::CursorStartSegment,
        Self::CursorStraighten,
        Self::CursorReset,
        Self::CursorDone,
        Self::TrackMatte,
        Self::MediaMatte,
        Self::MatteAlpha,
        Self::MatteAlphaInverted,
        Self::MatteLuma,
        Self::MatteLumaInverted,
        Self::ClearMatte,
    ];

    pub fn label(self) -> String {
        match self {
            Self::Library(command) => {
                return ct_i18n::tr!(
                    "palette-named-command",
                    category = tr("tool-library"),
                    name = command.label()
                );
            }
            Self::Zoom(command) => return command.label(),
            _ => {}
        }
        let label = tr(match self {
            Self::Library(_) | Self::Zoom(_) => unreachable!("delegated commands"),
            Self::AddCaption => "cap-add",
            Self::ImportCaptions => "cap-import",
            Self::ExportSrt => "cap-export-srt",
            Self::ExportVtt => "cap-export-vtt",
            Self::GenerateKeystrokes => "keystroke-generate",
            Self::DetachAudio => "palette-detach-audio",
            Self::ReplaceMedia => "palette-replace-media",
            Self::Shortcuts => "shortcut-title",
            Self::ProjectProperties => "palette-project-properties",
            Self::DrawPath => "path-draw",
            Self::EditPath => "path-edit",
            Self::EditCorners => "corner-edit",
            Self::FinishMotion => "path-done",
            Self::CursorOriginal => "cursor-image-original",
            Self::CursorArrow => "cursor-image-arrow",
            Self::CursorRing => "cursor-image-ring",
            Self::CursorCrosshair => "cursor-image-crosshair",
            Self::CursorCustom => "cursor-image-choose",
            Self::CursorPath => "cursor-edit-path",
            Self::CursorDeletePoint => "cursor-delete-point",
            Self::CursorStartSegment => "cursor-segment-start",
            Self::CursorStraighten => "cursor-straighten",
            Self::CursorReset => "cursor-reset-path",
            Self::CursorDone => "cursor-edit-done",
            Self::TrackMatte => "palette-track-matte",
            Self::MediaMatte => "palette-media-matte",
            Self::MatteAlpha => "palette-matte-alpha",
            Self::MatteAlphaInverted => "palette-matte-alpha-inverted",
            Self::MatteLuma => "palette-matte-luma",
            Self::MatteLumaInverted => "palette-matte-luma-inverted",
            Self::ClearMatte => "palette-clear-matte",
        });
        if matches!(
            self,
            Self::CursorOriginal
                | Self::CursorArrow
                | Self::CursorRing
                | Self::CursorCrosshair
                | Self::CursorCustom
        ) {
            ct_i18n::tr!(
                "palette-named-command",
                category = tr("cursor-image"),
                name = label
            )
        } else {
            label
        }
    }

    pub fn enabled(self, app: &EditorApp) -> bool {
        match self {
            Self::Library(command) => command.enabled(app),
            Self::Zoom(command) => command.enabled(app),
            Self::AddCaption | Self::ImportCaptions => !app.is_focused_scope_locked(),
            Self::Shortcuts | Self::ProjectProperties => true,
            Self::ExportSrt | Self::ExportVtt => !app.project().timeline.captions.cues.is_empty(),
            Self::GenerateKeystrokes => {
                super::selected(app).any(|(_, clip)| has_cursor(app, clip) && !clip.is_still())
            }
            Self::DetachAudio => super::selected(app).any(|(_, clip)| can_detach(clip)),
            Self::ReplaceMedia => ui::media_bin::commands::Command::Replace.enabled(app),
            Self::DrawPath | Self::EditCorners => one_visual(app).is_some(),
            Self::EditPath => {
                one_visual(app).is_some_and(|(_, clip)| clip.transform.motion_path.is_some())
            }
            Self::FinishMotion => app.state.canvas.motion_edit.is_some(),
            Self::CursorOriginal
            | Self::CursorArrow
            | Self::CursorRing
            | Self::CursorCrosshair
            | Self::CursorCustom => super::selected(app).any(|(_, clip)| has_cursor(app, clip)),
            Self::CursorPath => one_visual(app).is_some_and(|(_, clip)| has_cursor(app, clip)),
            Self::CursorDeletePoint | Self::CursorStartSegment => cursor_edit_unlocked(app),
            Self::CursorStraighten => {
                cursor_edit_unlocked(app)
                    && app.state.canvas.cursor_edit.is_some_and(|state| {
                        state.anchor.is_some_and(|time| time != state.selected)
                    })
            }
            Self::CursorReset => {
                one_visual(app).is_some_and(|(_, clip)| !clip.cursor.path.is_empty())
            }
            Self::CursorDone => app.state.canvas.cursor_edit.is_some(),
            Self::TrackMatte | Self::MediaMatte => one_visual(app).is_some(),
            Self::MatteAlpha
            | Self::MatteAlphaInverted
            | Self::MatteLuma
            | Self::MatteLumaInverted
            | Self::ClearMatte => {
                super::selected(app).any(|(_, clip)| clip.effects.matte.is_some())
            }
        }
    }

    pub fn execute(self, app: &mut EditorApp, ctx: &Context) {
        if !self.enabled(app) {
            return;
        }
        app.finish_live_edit();
        match self {
            Self::Library(command) => command.execute(app, ctx),
            Self::Zoom(command) => command.execute(app),
            Self::AddCaption => {
                app.state.active_tool = Tool::Captions;
                app.settings.show_tools = true;
                ui::captions::add(app, app.state.playhead);
            }
            Self::ImportCaptions => ui::captions::import_dialog(app),
            Self::ExportSrt => ui::captions::export_dialog(app, CaptionFormat::Srt),
            Self::ExportVtt => ui::captions::export_dialog(app, CaptionFormat::WebVtt),
            Self::GenerateKeystrokes => ui::annotations::keystrokes::generate(app),
            Self::DetachAudio => detach_audio(app),
            Self::ReplaceMedia => ui::media_bin::commands::Command::Replace.execute(app, ctx),
            Self::Shortcuts => {
                app.state.show_preferences = true;
                app.state.shortcuts.open = true;
            }
            Self::ProjectProperties => {
                app.set_selection(Vec::new());
                app.settings.show_properties = true;
            }
            Self::DrawPath | Self::EditPath | Self::EditCorners => {
                if let Some((id, _)) = one_visual(app) {
                    let mode = match self {
                        Self::DrawPath => MotionEdit::Draw(id),
                        Self::EditPath => MotionEdit::Path(id),
                        _ => MotionEdit::Corners(id),
                    };
                    ui::motion_canvas::begin_edit(app, mode);
                }
            }
            Self::FinishMotion => ui::motion_canvas::finish_edit(app),
            Self::CursorOriginal => ui::cursor_edit::set_replacement(app, None),
            Self::CursorArrow | Self::CursorRing | Self::CursorCrosshair => {
                let shape = match self {
                    Self::CursorArrow => BuiltInCursor::Arrow,
                    Self::CursorRing => BuiltInCursor::Ring,
                    _ => BuiltInCursor::Crosshair,
                };
                ui::cursor_edit::set_replacement(app, Some(CursorReplacement::BuiltIn(shape)));
            }
            Self::CursorCustom => ui::cursor_edit::choose_image(app),
            Self::CursorPath => ui::cursor_edit::open_selected(app),
            Self::CursorDeletePoint => ui::cursor_edit::delete_selected(app),
            Self::CursorStartSegment => ui::cursor_edit::start_segment(app),
            Self::CursorStraighten => ui::cursor_edit::straighten_selected(app),
            Self::CursorReset => {
                if let Some((id, _)) = one_visual(app) {
                    ui::cursor_edit::reset_path(app, id);
                }
            }
            Self::CursorDone => {
                app.state.canvas.cursor_edit = None;
            }
            Self::TrackMatte | Self::MediaMatte => {
                if let Some((id, _)) = one_visual(app) {
                    app.settings.show_properties = true;
                    ui::mattes::request_open(ctx, id);
                }
            }
            Self::MatteAlpha => matte_mode(app, Some(MatteMode::Alpha)),
            Self::MatteAlphaInverted => matte_mode(app, Some(MatteMode::AlphaInverted)),
            Self::MatteLuma => matte_mode(app, Some(MatteMode::Luma)),
            Self::MatteLumaInverted => matte_mode(app, Some(MatteMode::LumaInverted)),
            Self::ClearMatte => matte_mode(app, None),
        }
    }
}
