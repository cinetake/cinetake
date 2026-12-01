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
        tr("automation-title")
    }
    pub fn stable_id(self) -> &'static str {
        "automation.open"
    }
    pub fn enabled(self, _: &EditorApp) -> bool {
        true
    }
    pub fn execute(self, app: &mut EditorApp, ctx: &Context) {
        app.automation.panel.open = true;
        app.automation.panel.reveal_secret = false;
        ctx.request_repaint();
    }
}
