//! Application commands shared by menus, toolbar, command palette and shortcuts.

use egui::{Key, KeyboardShortcut, Modifiers};
use egui_phosphor::regular as icon;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    NewProject,
    OpenProject,
    SaveProject,
    SaveProjectAs,
    ProjectTheme,
    ProjectFormat,
    Training,
    PackProject,
    UnpackProject,
    ImportMedia,
    ImportImageSequence,
    ImportSvg,
    ImportLottie,
    ImportShotlist,
    ImportProjectPackage,
    GuidedTakes,
    CreateScreenshotTutorial,
    RemoveUnusedMedia,
    Export,
    ExportScenePackage,
    BatchExport,
    ExportFrame,
    Record,
    SelectRecordingRegion,
    RecoverRecordings,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Duplicate,
    Delete,
    RippleDelete,
    Split,
    GroupSelection,
    OpenGroup,
    Ungroup,
    LinkSelection,
    UnlinkSelection,
    SelectAll,
    CommandPalette,
    Preferences,
    ToggleTools,
    ToggleProperties,
    ToggleTheme,
    FullscreenPreview,
    TimelineZoomIn,
    TimelineZoomOut,
    TimelineZoomFit,
    PlayPause,
    GotoStart,
    GotoEnd,
    PrevFrame,
    NextFrame,
    PrevEditPoint,
    NextEditPoint,
    PrevMarker,
    NextMarker,
    GoToTime,
    MarkIn,
    MarkOut,
    LoopPlayback,
    ToggleSnapping,
    NudgeLeft,
    NudgeRight,
    AddMarker,
    AddClipMarker,
    ManageMarkers,
    AddTrack,
    TrackSettings,
    FreezeFrame,
    HoldFirstFrame,
    HoldLastFrame,
    SpeedUp,
    SlowDown,
    NormalSpeed,
    CheckForUpdates,
    BackgroundRemovalModel,
    About,
    Quit,
}

const fn sc(modifiers: Modifiers, key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(modifiers, key)
}

const CMD: Modifiers = Modifiers::COMMAND;
const CMD_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
const SHIFT: Modifiers = Modifiers::SHIFT;
const ALT: Modifiers = Modifiers::ALT;
const NONE: Modifiers = Modifiers::NONE;

impl Action {
    /// Persistent identifier, independent of the current UI language. Preserve the
    /// serialized name when renaming an action in code.
    pub fn stable_id(self) -> String {
        match serde_json::to_value(self).expect("unit action serializes") {
            serde_json::Value::String(id) => id,
            _ => unreachable!("unit action serializes as a string"),
        }
    }
    /// The actions available on this platform and in this build.
    pub fn offered() -> impl Iterator<Item = Action> {
        let import = crate::scene_package::project::enabled();
        Self::ALL
            .iter()
            .copied()
            .filter(move |action| match action {
                Action::ImportProjectPackage => import,
                Action::CheckForUpdates => cfg!(windows),
                _ => true,
            })
    }
    pub const ALL: &'static [Action] = &[
        Action::NewProject,
        Action::OpenProject,
        Action::SaveProject,
        Action::SaveProjectAs,
        Action::ProjectTheme,
        Action::ProjectFormat,
        Action::Training,
        Action::PackProject,
        Action::UnpackProject,
        Action::ImportMedia,
        Action::ImportImageSequence,
        Action::ImportSvg,
        Action::ImportLottie,
        Action::ImportShotlist,
        Action::ImportProjectPackage,
        Action::GuidedTakes,
        Action::CreateScreenshotTutorial,
        Action::RemoveUnusedMedia,
        Action::Export,
        Action::ExportScenePackage,
        Action::BatchExport,
        Action::ExportFrame,
        Action::Record,
        Action::SelectRecordingRegion,
        Action::RecoverRecordings,
        Action::Undo,
        Action::Redo,
        Action::Cut,
        Action::Copy,
        Action::Paste,
        Action::Duplicate,
        Action::Delete,
        Action::RippleDelete,
        Action::Split,
        Action::GroupSelection,
        Action::OpenGroup,
        Action::Ungroup,
        Action::LinkSelection,
        Action::UnlinkSelection,
        Action::SelectAll,
        Action::CommandPalette,
        Action::Preferences,
        Action::ToggleTools,
        Action::ToggleProperties,
        Action::ToggleTheme,
        Action::FullscreenPreview,
        Action::TimelineZoomIn,
        Action::TimelineZoomOut,
        Action::TimelineZoomFit,
        Action::PlayPause,
        Action::GotoStart,
        Action::GotoEnd,
        Action::PrevFrame,
        Action::NextFrame,
        Action::PrevEditPoint,
        Action::NextEditPoint,
        Action::PrevMarker,
        Action::NextMarker,
        Action::GoToTime,
        Action::MarkIn,
        Action::MarkOut,
        Action::LoopPlayback,
        Action::ToggleSnapping,
        Action::NudgeLeft,
        Action::NudgeRight,
        Action::AddMarker,
        Action::AddClipMarker,
        Action::ManageMarkers,
        Action::AddTrack,
        Action::TrackSettings,
        Action::FreezeFrame,
        Action::HoldFirstFrame,
        Action::HoldLastFrame,
        Action::SpeedUp,
        Action::SlowDown,
        Action::NormalSpeed,
        Action::CheckForUpdates,
        Action::BackgroundRemovalModel,
        Action::About,
        Action::Quit,
    ];

    /// Fluent message id of the label.
    pub fn label_id(self) -> &'static str {
        match self {
            Action::NewProject => "action-new-project",
            Action::OpenProject => "action-open-project",
            Action::SaveProject => "action-save-project",
            Action::SaveProjectAs => "action-save-project-as",
            Action::ProjectTheme => "project-theme-title",
            Action::ProjectFormat => "project-format-title",
            Action::Training => "training-title",
            Action::PackProject => "package-pack",
            Action::UnpackProject => "package-unpack",
            Action::ImportMedia => "action-import-media",
            Action::ImportImageSequence => "sequence-title",
            Action::ImportSvg => "svg-import-title",
            Action::ImportLottie => "lottie-import-title",
            Action::ImportShotlist => "shotlist-title",
            Action::ImportProjectPackage => "project-import-title",
            Action::GuidedTakes => "take-session-title",
            Action::CreateScreenshotTutorial => "tutorial-title",
            Action::RemoveUnusedMedia => "media-remove-unused",
            Action::Export => "action-export",
            Action::ExportScenePackage => "scene-package-title",
            Action::BatchExport => "batch-title",
            Action::ExportFrame => "action-export-frame",
            Action::Record => "action-record",
            Action::SelectRecordingRegion => "recorder-region-action",
            Action::RecoverRecordings => "recording-recovery-action",
            Action::Undo => "action-undo",
            Action::Redo => "action-redo",
            Action::Cut => "action-cut",
            Action::Copy => "action-copy",
            Action::Paste => "action-paste",
            Action::Duplicate => "action-duplicate",
            Action::Delete => "action-delete",
            Action::RippleDelete => "action-ripple-delete",
            Action::Split => "action-split",
            Action::GroupSelection => "group-selection",
            Action::OpenGroup => "group-open",
            Action::Ungroup => "group-ungroup",
            Action::LinkSelection => "clip-link",
            Action::UnlinkSelection => "clip-unlink",
            Action::SelectAll => "action-select-all",
            Action::CommandPalette => "action-command-palette",
            Action::Preferences => "action-preferences",
            Action::ToggleTools => "action-toggle-tools",
            Action::ToggleProperties => "action-toggle-properties",
            Action::ToggleTheme => "action-toggle-theme",
            Action::FullscreenPreview => "action-fullscreen-preview",
            Action::TimelineZoomIn => "action-timeline-zoom-in",
            Action::TimelineZoomOut => "action-timeline-zoom-out",
            Action::TimelineZoomFit => "action-timeline-zoom-fit",
            Action::PlayPause => "action-play-pause",
            Action::GotoStart => "action-goto-start",
            Action::GotoEnd => "action-goto-end",
            Action::PrevFrame => "action-prev-frame",
            Action::NextFrame => "action-next-frame",
            Action::PrevEditPoint => "action-prev-edit-point",
            Action::NextEditPoint => "action-next-edit-point",
            Action::PrevMarker => "action-prev-marker",
            Action::NextMarker => "action-next-marker",
            Action::GoToTime => "action-goto-time",
            Action::MarkIn => "action-mark-in",
            Action::MarkOut => "action-mark-out",
            Action::LoopPlayback => "action-loop-playback",
            Action::ToggleSnapping => "timeline-snapping",
            Action::NudgeLeft => "action-nudge-left",
            Action::NudgeRight => "action-nudge-right",
            Action::AddMarker => "action-add-marker",
            Action::AddClipMarker => "marker-add-clip",
            Action::ManageMarkers => "marker-manage",
            Action::AddTrack => "action-add-track",
            Action::TrackSettings => "track-settings-title",
            Action::FreezeFrame => "action-freeze-frame",
            Action::HoldFirstFrame => "action-hold-first-frame",
            Action::HoldLastFrame => "action-hold-last-frame",
            Action::SpeedUp => "action-speed-up",
            Action::SlowDown => "action-slow-down",
            Action::NormalSpeed => "action-normal-speed",
            Action::CheckForUpdates => "action-check-for-updates",
            Action::BackgroundRemovalModel => "action-background-model",
            Action::About => "action-about",
            Action::Quit => "action-quit",
        }
    }

    /// Localized label.
    pub fn label(self) -> String {
        match self {
            Action::About => ct_i18n::tr!("action-about", app = ct_brand::APP_NAME),
            _ => ct_i18n::tr(self.label_id()),
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Action::NewProject => icon::FILE_PLUS,
            Action::OpenProject => icon::FOLDER_OPEN,
            Action::RecoverRecordings => icon::ARROW_COUNTER_CLOCKWISE,
            Action::SaveProject | Action::SaveProjectAs => icon::FLOPPY_DISK,
            Action::ProjectTheme => icon::PALETTE,
            Action::ProjectFormat => icon::FRAME_CORNERS,
            Action::Training => icon::LIST_CHECKS,
            Action::PackProject | Action::UnpackProject => icon::FOLDER_OPEN,
            Action::ImportMedia => icon::DOWNLOAD_SIMPLE,
            Action::ImportImageSequence => icon::IMAGES,
            Action::ImportSvg => icon::SHAPES,
            Action::ImportLottie => icon::FILM_STRIP,
            Action::ImportShotlist => icon::LIST_CHECKS,
            Action::ImportProjectPackage => icon::FILM_STRIP,
            Action::GuidedTakes => icon::LIST_CHECKS,
            Action::CreateScreenshotTutorial => icon::IMAGES,
            Action::RemoveUnusedMedia => icon::TRASH,
            Action::Export => icon::EXPORT,
            Action::ExportScenePackage => icon::EXPORT,
            Action::BatchExport => icon::EXPORT,
            Action::ExportFrame => icon::IMAGE,
            Action::Record => icon::RECORD,
            Action::SelectRecordingRegion => icon::SELECTION,
            Action::Undo => icon::ARROW_U_UP_LEFT,
            Action::Redo => icon::ARROW_U_UP_RIGHT,
            Action::Cut => icon::SCISSORS,
            Action::Copy => icon::COPY,
            Action::Duplicate => icon::COPY,
            Action::Paste => icon::CLIPBOARD,
            Action::Delete | Action::RippleDelete => icon::TRASH,
            Action::Split => icon::SCISSORS,
            Action::GroupSelection => icon::SQUARES_FOUR,
            Action::OpenGroup => icon::FOLDER_OPEN,
            Action::Ungroup => icon::SQUARES_FOUR,
            Action::LinkSelection | Action::UnlinkSelection => icon::LINK,
            Action::SelectAll => icon::SQUARES_FOUR,
            Action::CommandPalette => icon::COMMAND,
            Action::Preferences => icon::GEAR,
            Action::ToggleTools => icon::SIDEBAR,
            Action::ToggleProperties => icon::SLIDERS,
            Action::ToggleTheme => icon::MOON,
            Action::FullscreenPreview => icon::CORNERS_OUT,
            Action::TimelineZoomIn => icon::MAGNIFYING_GLASS_PLUS,
            Action::TimelineZoomOut => icon::MAGNIFYING_GLASS_MINUS,
            Action::TimelineZoomFit => icon::CORNERS_OUT,
            Action::PlayPause => icon::PLAY,
            Action::GotoStart => icon::SKIP_BACK,
            Action::GotoEnd => icon::SKIP_FORWARD,
            Action::PrevFrame => icon::CARET_LEFT,
            Action::NextFrame => icon::CARET_RIGHT,
            Action::PrevEditPoint => icon::ARROW_LINE_LEFT,
            Action::NextEditPoint => icon::ARROW_LINE_RIGHT,
            Action::PrevMarker => icon::FLAG,
            Action::NextMarker => icon::FLAG,
            Action::GoToTime => icon::CLOCK,
            Action::MarkIn => icon::BRACKETS_SQUARE,
            Action::MarkOut => icon::BRACKETS_SQUARE,
            Action::LoopPlayback => icon::REPEAT,
            Action::ToggleSnapping => icon::MAGNET,
            Action::NudgeLeft => icon::CARET_DOUBLE_LEFT,
            Action::NudgeRight => icon::CARET_DOUBLE_RIGHT,
            Action::AddMarker => icon::FLAG,
            Action::AddClipMarker | Action::ManageMarkers => icon::FLAG,
            Action::AddTrack => icon::PLUS,
            Action::TrackSettings => icon::GEAR,
            Action::FreezeFrame => icon::SNOWFLAKE,
            Action::HoldFirstFrame => icon::ARROW_LINE_LEFT,
            Action::HoldLastFrame => icon::ARROW_LINE_RIGHT,
            Action::SpeedUp => icon::FAST_FORWARD,
            Action::SlowDown => icon::PERSON_SIMPLE_WALK,
            Action::NormalSpeed => icon::GAUGE,
            Action::CheckForUpdates => icon::ARROWS_CLOCKWISE,
            Action::BackgroundRemovalModel => icon::USER_FOCUS,
            Action::About => icon::INFO,
            Action::Quit => icon::X,
        }
    }

    /// Default keyboard shortcut. `COMMAND` is Ctrl on Windows/Linux and Cmd on macOS.
    pub fn shortcut(self) -> Option<KeyboardShortcut> {
        Some(match self {
            Action::NewProject => sc(CMD, Key::N),
            Action::OpenProject => sc(CMD, Key::O),
            Action::SaveProject => sc(CMD, Key::S),
            Action::SaveProjectAs => sc(CMD_SHIFT, Key::S),
            Action::ImportMedia => sc(CMD, Key::I),
            Action::Export => sc(CMD, Key::E),
            Action::ExportFrame => sc(CMD_SHIFT, Key::E),
            Action::Record => sc(CMD, Key::R),
            Action::Undo => sc(CMD, Key::Z),
            Action::Redo => sc(CMD, Key::Y),
            Action::Cut => sc(CMD, Key::X),
            Action::Copy => sc(CMD, Key::C),
            Action::Duplicate => sc(CMD, Key::D),
            Action::Paste => sc(CMD, Key::V),
            Action::Delete => sc(NONE, Key::Delete),
            Action::RippleDelete => sc(CMD, Key::Delete),
            Action::Split => sc(NONE, Key::S),
            Action::GroupSelection => sc(CMD, Key::G),
            Action::Ungroup => sc(CMD_SHIFT, Key::G),
            Action::SelectAll => sc(CMD, Key::A),
            Action::CommandPalette => sc(CMD, Key::K),
            Action::Preferences => sc(CMD, Key::Comma),
            Action::ToggleTools => sc(CMD, Key::Num1),
            Action::ToggleProperties => sc(CMD, Key::Num2),
            Action::TimelineZoomIn => sc(CMD, Key::Plus),
            Action::TimelineZoomOut => sc(CMD, Key::Minus),
            Action::TimelineZoomFit => sc(CMD, Key::Num0),
            Action::FullscreenPreview => sc(NONE, Key::F11),
            Action::PlayPause => sc(NONE, Key::Space),
            Action::GotoStart => sc(NONE, Key::Home),
            Action::GotoEnd => sc(NONE, Key::End),
            Action::PrevFrame => sc(NONE, Key::ArrowLeft),
            Action::NextFrame => sc(NONE, Key::ArrowRight),
            Action::PrevEditPoint => sc(NONE, Key::ArrowUp),
            Action::NextEditPoint => sc(NONE, Key::ArrowDown),
            Action::PrevMarker => sc(CMD, Key::ArrowLeft),
            Action::NextMarker => sc(CMD, Key::ArrowRight),
            Action::GoToTime => sc(CMD, Key::T),
            Action::MarkIn => sc(NONE, Key::I),
            Action::MarkOut => sc(NONE, Key::O),
            Action::LoopPlayback => sc(CMD, Key::L),
            Action::ToggleSnapping => sc(NONE, Key::N),
            Action::NudgeLeft => sc(ALT, Key::ArrowLeft),
            Action::NudgeRight => sc(ALT, Key::ArrowRight),
            Action::AddMarker => sc(NONE, Key::M),
            Action::FreezeFrame => sc(SHIFT, Key::F),
            Action::SpeedUp => sc(CMD_SHIFT, Key::ArrowUp),
            Action::SlowDown => sc(CMD_SHIFT, Key::ArrowDown),
            Action::Quit => sc(CMD, Key::Q),
            Action::ToggleTheme
            | Action::ImportImageSequence
            | Action::ImportSvg
            | Action::ImportLottie
            | Action::ImportShotlist
            | Action::ImportProjectPackage
            | Action::GuidedTakes
            | Action::CreateScreenshotTutorial
            | Action::RemoveUnusedMedia
            | Action::AddClipMarker
            | Action::ManageMarkers
            | Action::LinkSelection
            | Action::UnlinkSelection
            | Action::ExportScenePackage
            | Action::BatchExport
            | Action::ProjectTheme
            | Action::ProjectFormat
            | Action::Training
            | Action::PackProject
            | Action::UnpackProject
            | Action::OpenGroup
            | Action::AddTrack
            | Action::TrackSettings
            | Action::HoldFirstFrame
            | Action::HoldLastFrame
            | Action::NormalSpeed
            | Action::RecoverRecordings
            | Action::SelectRecordingRegion
            | Action::CheckForUpdates
            | Action::BackgroundRemovalModel
            | Action::About => return None,
        })
    }

    /// Additional shortcuts that trigger the same action.
    pub fn alternate_shortcuts(self) -> &'static [KeyboardShortcut] {
        const REDO: &[KeyboardShortcut] = &[sc(CMD_SHIFT, Key::Z)];
        const ZOOM_IN: &[KeyboardShortcut] = &[sc(CMD, Key::Equals)];
        match self {
            Action::Redo => REDO,
            Action::TimelineZoomIn => ZOOM_IN,
            _ => &[],
        }
    }

    /// All shortcuts of all actions, most specific first.
    ///
    /// egui ignores extra Shift/Alt when matching, so `Ctrl+Shift+S` must be checked
    /// before `Ctrl+S`.
    pub fn shortcut_table() -> Vec<(KeyboardShortcut, Action)> {
        let mut table: Vec<(KeyboardShortcut, Action)> = Action::ALL
            .iter()
            .flat_map(|&a| {
                a.shortcut()
                    .into_iter()
                    .chain(a.alternate_shortcuts().iter().copied())
                    .map(move |s| (s, a))
            })
            .collect();
        table.sort_by_key(|(s, _)| std::cmp::Reverse(modifier_count(s.modifiers)));
        table
    }
}

fn modifier_count(m: Modifiers) -> u8 {
    m.alt as u8 + m.shift as u8 + (m.ctrl || m.command || m.mac_cmd) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn all_actions_are_listed_once() {
        let set: HashSet<_> = Action::ALL.iter().collect();
        assert_eq!(set.len(), Action::ALL.len());
    }

    #[test]
    fn shortcuts_are_unique() {
        let mut seen = HashSet::new();
        for (shortcut, action) in Action::shortcut_table() {
            assert!(seen.insert(shortcut), "duplicate shortcut for {action:?}");
        }
    }

    #[test]
    fn specific_shortcuts_come_first() {
        let table = Action::shortcut_table();
        let pos = |a: Action, m: Modifiers| {
            table
                .iter()
                .position(|(s, act)| *act == a && s.modifiers == m)
                .unwrap()
        };
        assert!(pos(Action::SaveProjectAs, CMD_SHIFT) < pos(Action::SaveProject, CMD));
        assert!(pos(Action::Redo, CMD_SHIFT) < pos(Action::Undo, CMD));
        assert!(pos(Action::RippleDelete, CMD) < pos(Action::Delete, NONE));
    }

    #[test]
    fn every_label_id_exists_in_english() {
        let ids = ct_i18n::message_ids(ct_i18n::Language::English);
        for action in Action::ALL {
            assert!(ids.contains(action.label_id()), "{:?}", action);
        }
    }
}
