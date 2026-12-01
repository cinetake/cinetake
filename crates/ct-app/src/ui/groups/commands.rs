//! Stable group-tab navigation targets; navigation never edits the project.
use crate::app::EditorApp;
use ct_model::ClipId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Main,
    Parent,
    CloseCurrent,
}
impl Command {
    pub const ALL: [Self; 3] = [Self::Main, Self::Parent, Self::CloseCurrent];
    pub fn label(self) -> String {
        ct_i18n::tr(match self {
            Self::Main => "group-main-timeline",
            Self::Parent => "palette-group-parent",
            Self::CloseCurrent => "palette-group-close-current",
        })
    }
    pub fn stable_id(self) -> &'static str {
        match self {
            Self::Main => "group.main",
            Self::Parent => "group.parent",
            Self::CloseCurrent => "group.close_current",
        }
    }
    pub fn enabled(self, app: &EditorApp) -> bool {
        !app.is_dragging_edit() && !app.doc.editor.path().is_empty()
    }
    pub fn execute(self, app: &mut EditorApp) {
        if !self.enabled(app) {
            return;
        }
        let path = app.doc.editor.path().to_vec();
        match self {
            Self::Main => super::navigate(app, Vec::new()),
            Self::Parent => super::navigate(app, path[..path.len() - 1].to_vec()),
            Self::CloseCurrent => close(app, path),
        }
    }
}

pub(super) fn close(app: &mut EditorApp, path: Vec<ClipId>) {
    if app.is_dragging_edit() || path.is_empty() {
        return;
    }
    if app.doc.editor.path() == path {
        super::navigate(app, path[..path.len() - 1].to_vec());
    }
    app.state.groups.tabs.retain(|tab| tab != &path);
    app.state.groups.views.remove(&path);
}

#[derive(Debug, Clone)]
pub struct TabCommand {
    document: u64,
    revision: u64,
    path: Vec<ClipId>,
    name: String,
    close: bool,
}
impl TabCommand {
    pub fn all(app: &EditorApp) -> Vec<Self> {
        app.state
            .groups
            .tabs
            .iter()
            .enumerate()
            .flat_map(|(index, path)| {
                let name = (1..=path.len())
                    .map(|depth| super::label(app, &path[..depth]))
                    .collect::<Vec<_>>()
                    .join(" › ");
                // The tab ordinal also distinguishes identically named siblings.
                let name = ct_i18n::tr!(
                    "palette-group-target",
                    name = name,
                    index = (index + 1) as i64
                );
                [false, true].map(|close| Self {
                    document: app.doc.instance_id(),
                    revision: app.doc.editor.revision(),
                    path: path.clone(),
                    name: name.clone(),
                    close,
                })
            })
            .collect()
    }
    pub fn label(&self) -> String {
        ct_i18n::tr!(
            if self.close {
                "group-close-tab"
            } else {
                "group-tab"
            },
            name = self.name.clone()
        )
    }
    pub fn enabled(&self, app: &EditorApp) -> bool {
        self.document == app.doc.instance_id()
            && self.revision == app.doc.editor.revision()
            && !app.is_dragging_edit()
            && app.state.groups.tabs.contains(&self.path)
            && app.root_project().timeline.at_path(&self.path).is_some()
    }
    pub fn execute(&self, app: &mut EditorApp) {
        if !self.enabled(app) {
            return;
        }
        if self.close {
            close(app, self.path.clone());
        } else {
            super::navigate(app, self.path.clone());
        }
    }
}
