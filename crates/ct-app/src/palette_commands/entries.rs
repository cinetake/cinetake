//! Contextual entries own their exact targets rather than retaining row indices.
use super::{Command, all};
use crate::{EditorApp, fuzzy, ui};

#[derive(Debug, Clone)]
pub enum Entry {
    Command(Command),
    Recent(ui::menu_bar::commands::RecentProject),
    Favorite(ui::annotations::commands::FavoriteCommand),
    GroupTab(ui::groups::commands::TabCommand),
}
impl Entry {
    pub fn label(&self) -> String {
        match self {
            Self::Command(command) => command.label(),
            Self::Recent(command) => command.label(),
            Self::Favorite(command) => command.label(),
            Self::GroupTab(command) => command.label(),
        }
    }
    pub fn icon(&self) -> &'static str {
        match self {
            Self::Command(command) => command.icon(),
            _ => egui_phosphor::regular::FOLDER,
        }
    }
    pub fn shortcut(&self, app: &EditorApp) -> Option<egui::KeyboardShortcut> {
        match self {
            Self::Command(command) => command.shortcut(app),
            _ => None,
        }
    }
    pub fn enabled(&self, app: &EditorApp) -> bool {
        match self {
            Self::Command(command) => command.enabled(app),
            Self::Recent(command) => command.enabled(app),
            Self::Favorite(command) => command.enabled(app),
            Self::GroupTab(command) => command.enabled(app),
        }
    }
    pub fn execute(&self, app: &mut EditorApp, ctx: &egui::Context) {
        if !self.enabled(app) {
            return;
        }
        match self {
            Self::Command(command) => command.execute(app, ctx),
            Self::Recent(command) => command.execute(app),
            Self::Favorite(command) => command.execute(app),
            Self::GroupTab(command) => command.execute(app),
        }
    }
}

pub fn all_for(app: &EditorApp) -> Vec<Entry> {
    let mut entries: Vec<_> = all().into_iter().map(Entry::Command).collect();
    entries.extend(
        ui::behaviors::commands::Command::for_selection(app)
            .into_iter()
            .map(|command| Entry::Command(Command::BehaviorControl(command))),
    );
    entries.extend(
        ui::motion_canvas::commands::RemovePoint::for_selection(app)
            .into_iter()
            .map(|command| Entry::Command(Command::MotionPoint(command))),
    );
    entries.extend(
        app.settings
            .recent_projects
            .iter()
            .cloned()
            .map(|path| Entry::Recent(ui::menu_bar::commands::RecentProject::new(path))),
    );
    for index in 0..app.settings.favorite_annotations.len() {
        for remove in [false, true] {
            if let Some(command) =
                ui::annotations::commands::FavoriteCommand::for_index(app, index, remove)
            {
                entries.push(Entry::Favorite(command));
            }
        }
    }
    entries.extend(
        ui::groups::commands::TabCommand::all(app)
            .into_iter()
            .map(Entry::GroupTab),
    );
    entries
}

pub fn matches_for(app: &EditorApp, query: &str) -> Vec<Entry> {
    let mut scored: Vec<_> = all_for(app)
        .into_iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            fuzzy::score(query, &entry.label()).map(|score| (score, index, entry))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, _, entry)| entry).collect()
}
