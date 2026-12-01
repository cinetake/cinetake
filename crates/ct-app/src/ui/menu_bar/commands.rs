//! Menu operations that are not part of the shortcut Action registry.
use crate::app::{EditorApp, Pending};
use ct_i18n::{Language, tr};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Language(Option<Language>),
    ClearSelection,
}
impl Command {
    pub fn all() -> Vec<Self> {
        std::iter::once(Self::Language(None))
            .chain(
                Language::ALL
                    .into_iter()
                    .map(|language| Self::Language(Some(language))),
            )
            .chain([Self::ClearSelection])
            .collect()
    }
    pub fn label(self) -> String {
        match self {
            Self::Language(language) => ct_i18n::tr!(
                "palette-language",
                name = language.map_or_else(
                    || ct_i18n::tr!(
                        "language-system",
                        language = Language::detect_system().native_name()
                    ),
                    |language| language.native_name().to_owned()
                )
            ),
            Self::ClearSelection => tr("palette-clear-selection"),
        }
    }
    pub fn stable_id(self) -> String {
        match self {
            Self::Language(language) => {
                format!("language.{}", language.map_or("system", Language::code))
            }
            Self::ClearSelection => "selection.clear".into(),
        }
    }
    pub fn enabled(self, app: &EditorApp) -> bool {
        match self {
            Self::Language(_) => true,
            Self::ClearSelection => {
                !app.state.selection.is_empty() || app.state.timeline.range.is_some()
            }
        }
    }
    pub fn execute(self, app: &mut EditorApp, ctx: &egui::Context) {
        if !self.enabled(app) {
            return;
        }
        app.finish_live_edit();
        match self {
            Self::Language(language) => app.set_language(ctx, language),
            Self::ClearSelection => app.clear_selection(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct RecentProject {
    path: PathBuf,
}
impl RecentProject {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
    pub fn label(&self) -> String {
        ct_i18n::tr!(
            "palette-recent-project",
            name = self.path.display().to_string()
        )
    }
    pub fn enabled(&self, app: &EditorApp) -> bool {
        self.path.is_file() && app.settings.recent_projects.contains(&self.path)
    }
    pub fn execute(&self, app: &mut EditorApp) {
        if self.enabled(app) {
            app.finish_live_edit();
            app.request(Pending::Open(Some(self.path.clone())));
        }
    }
}
