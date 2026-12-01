use crate::EditorApp;
use ct_i18n::tr;
use egui::Context;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Open,
}

impl Command {
    pub const ALL: [Self; 1] = [Self::Open];
    pub fn label(self) -> String {
        tr("timed-layout-title")
    }
    pub fn stable_id(self) -> &'static str {
        "layout.timed.open"
    }
    pub fn enabled(self, app: &EditorApp) -> bool {
        super::can_open(app)
    }
    pub fn execute(self, app: &mut EditorApp, _: &Context) {
        super::open(app);
    }
}
