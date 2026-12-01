use crate::EditorApp;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Retry,
    Refresh,
    RefreshLayout,
}

impl Command {
    pub const ALL: [Self; 3] = [Self::Retry, Self::Refresh, Self::RefreshLayout];
    pub fn stable_id(self) -> &'static str {
        match self {
            Self::Retry => "audio_levels.retry",
            Self::Refresh => "audio_levels.refresh",
            Self::RefreshLayout => "audio_levels.layout_refresh",
        }
    }
    pub fn label(self) -> String {
        ct_i18n::tr(match self {
            Self::Retry => "audio-levels-retry",
            Self::Refresh => "audio-levels-refresh",
            Self::RefreshLayout => "audio-levels-layout-refresh",
        })
    }
    pub fn enabled(self, app: &EditorApp) -> bool {
        match self {
            Self::Retry => app.composition_levels.can_retry(),
            Self::Refresh => app.composition_levels.is_active(),
            Self::RefreshLayout => app.state.quick_layout.is_some(),
        }
    }
    pub fn execute(self, app: &mut EditorApp) {
        if !self.enabled(app) {
            return;
        }
        match self {
            Self::Retry => app.retry_audio_levels(),
            Self::Refresh => app.refresh_audio_levels(),
            Self::RefreshLayout => crate::ui::quick_layout::refresh(app),
        }
    }
}
