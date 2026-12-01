//! Shared narration actions. Eligibility never enumerates or opens audio devices.
use crate::app::EditorApp;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Start,
    Stop,
    Refresh,
    ToggleMute,
}

impl Command {
    pub const ALL: [Self; 4] = [Self::Start, Self::Stop, Self::Refresh, Self::ToggleMute];
    pub fn label(self) -> String {
        ct_i18n::tr(match self {
            Self::Start => "narration-start",
            Self::Stop => "narration-stop",
            Self::Refresh => "narration-refresh",
            Self::ToggleMute => "narration-mute",
        })
    }
    pub fn stable_id(self) -> &'static str {
        match self {
            Self::Start => "narration.start",
            Self::Stop => "narration.stop",
            Self::Refresh => "narration.refresh",
            Self::ToggleMute => "narration.mute",
        }
    }

    pub fn disabled_hint(self, app: &EditorApp) -> String {
        ct_i18n::tr(if self == Self::Start && app.is_focused_scope_locked() {
            "edit-error-locked"
        } else if self == Self::Start && !app.state.narration.microphone_available() {
            "narration-no-mic"
        } else {
            "palette-unavailable"
        })
    }
    pub fn enabled(self, app: &EditorApp) -> bool {
        let state = &app.state.narration;
        let recording = state.session.is_some();
        if self == Self::Stop {
            return recording;
        }
        if recording || app.is_recorder_open() {
            return false;
        }
        match self {
            Self::Refresh | Self::ToggleMute => true,
            Self::Start => can_begin(app) && state.microphone_available(),
            Self::Stop => unreachable!(),
        }
    }
    pub fn execute(self, app: &mut EditorApp) {
        if !self.enabled(app) {
            return;
        }
        app.finish_live_edit();
        match self {
            Self::Start => super::start(app),
            Self::Stop => super::finish(app),
            Self::Refresh => app.state.narration.refresh(),
            Self::ToggleMute => {
                app.state.narration.mute_timeline = !app.state.narration.mute_timeline
            }
        }
    }
}

/// Project/session eligibility shared with adoption of an already-open source.
/// Device-catalog availability only applies when Start must open a microphone.
pub(super) fn can_begin(app: &EditorApp) -> bool {
    !super::in_progress(app)
        && !app.is_recorder_open()
        && !app.is_focused_scope_locked()
        && app.state.export_run.is_none()
        && app.state.batch_export.is_none()
        && !app.state.project_package.is_busy()
        && !app.state.media_replace.is_open()
}

#[cfg(test)]
mod tests;
