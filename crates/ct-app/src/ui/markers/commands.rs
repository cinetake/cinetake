//! Marker navigation and deletion keep the explicit selected marker address.
use crate::app::EditorApp;
use ct_i18n::tr;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    OpenSelected,
    RemoveSelected,
    Close,
    CopyChapters,
}
impl Command {
    pub const ALL: [Self; 4] = [
        Self::OpenSelected,
        Self::RemoveSelected,
        Self::Close,
        Self::CopyChapters,
    ];
    pub fn label(self) -> String {
        tr(match self {
            Self::OpenSelected => "palette-marker-edit",
            Self::RemoveSelected => "marker-remove",
            Self::Close => "palette-marker-close",
            Self::CopyChapters => "marker-copy-chapters",
        })
    }
    pub fn stable_id(self) -> &'static str {
        match self {
            Self::OpenSelected => "marker.edit",
            Self::RemoveSelected => "marker.remove",
            Self::Close => "marker.close",
            Self::CopyChapters => "marker.copy_chapters",
        }
    }
    pub fn enabled(self, app: &EditorApp) -> bool {
        if self == Self::Close {
            return app.state.markers.open;
        }
        if self == Self::CopyChapters {
            return super::chapters::available(app);
        }
        app.state.markers.selected.as_ref().is_some_and(|address| {
            super::stored(app, address).is_some()
                && (self == Self::OpenSelected || super::editable(app, address))
        })
    }
    pub fn execute(self, app: &mut EditorApp) {
        if !self.enabled(app) {
            return;
        }
        app.finish_live_edit();
        match self {
            Self::OpenSelected => super::open(app),
            Self::RemoveSelected => super::remove(app, app.state.markers.selected.clone().unwrap()),
            Self::Close => {
                app.state.markers.open = false;
                app.state.markers.cancel_reveal();
            }
            Self::CopyChapters => super::chapters::copy(app),
        }
    }
}

#[cfg(test)]
#[path = "commands/id_tests.rs"]
mod id_tests;
