//! Ordinary editable take projects, with explicit current-editor ownership.
//! No recorder, session ledger, project schema or settings persistence is added.
mod admission;
#[cfg(test)]
mod tests;

use crate::{EditorApp, document::Document, scoped_editor::EditorOwner};
use ct_model::{FrameRate, Project, ProjectError};
use std::{
    fmt,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub(crate) struct Workspace {
    owner: EditorOwner,
    document: u64,
    epoch: u64,
    path: PathBuf,
}
#[derive(Debug)]
pub(crate) enum WorkspaceError {
    Dirty,
    Busy,
    NotRoot,
    WrongOwner,
    InvalidPath,
    InvalidSettings,
    Io(std::io::Error),
    Project(ProjectError),
    Edit(ct_model::EditError),
}
impl fmt::Display for WorkspaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Dirty => f.write_str("current document has unsaved changes"),
            Self::Busy => f.write_str("finish the active editor operation first"),
            Self::NotRoot => f.write_str("take workspaces require root timeline focus"),
            Self::WrongOwner => f.write_str("take workspace owner, path or history epoch changed"),
            Self::InvalidPath => f.write_str("expected an absolute ordinary project path"),
            Self::InvalidSettings => f.write_str("invalid take canvas, frame rate or sample rate"),
            Self::Io(e) => write!(f, "{e}"),
            Self::Project(e) => write!(f, "{e}"),
            Self::Edit(e) => write!(f, "{e}"),
        }
    }
}
impl std::error::Error for WorkspaceError {}
impl From<ProjectError> for WorkspaceError {
    fn from(e: ProjectError) -> Self {
        Self::Project(e)
    }
}
impl From<std::io::Error> for WorkspaceError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}
type Result<T> = std::result::Result<T, WorkspaceError>;

impl Workspace {
    /// Root owns safe session path allocation and validates the complete guide
    /// profile. This helper validates ordinary project settings independently.
    pub fn create(
        app: &mut EditorApp,
        path: &Path,
        canvas: [u32; 2],
        fps: FrameRate,
        sample_rate: u32,
    ) -> Result<Self> {
        admission::ready(app, true)?;
        admission::settings(canvas, fps, sample_rate)?;
        let path = admission::new_path(path)?;
        let mut project = Project::default();
        project.settings.canvas = canvas;
        project.settings.frame_rate = fps;
        project.settings.sample_rate = sample_rate;
        let mut doc = Document::new(project, None);
        // All fallible publication precedes document replacement. The no-clobber
        // persistence primitive retains an existing destination byte for byte.
        doc.save_as_new(&path)?;
        Ok(Self::adopt(app, doc))
    }
    pub fn open(app: &mut EditorApp, path: &Path) -> Result<Self> {
        admission::ready(app, true)?;
        admission::path_shape(path)?;
        let path = path.canonicalize()?;
        if !path.is_file() {
            return Err(WorkspaceError::InvalidPath);
        }
        let doc = Document::open(&path)?;
        admission::project(doc.root_project())?;
        Ok(Self::adopt(app, doc))
    }
    fn adopt(app: &mut EditorApp, doc: Document) -> Self {
        let show_tools = app.settings.show_tools;
        app.load_document(doc);
        // load_document enables the drawer for normal project opening. A guided
        // workspace must preserve the user's actual preference without saving it.
        app.settings.show_tools = show_tools;
        Self {
            owner: app.doc.editor.owner(),
            document: app.doc.instance_id(),
            epoch: app.doc.editor.identity_epoch(),
            path: app.doc.path.clone().expect("saved workspace path"),
        }
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    fn same_document(&self, app: &EditorApp) -> bool {
        self.owner == app.doc.editor.owner()
            && self.document == app.doc.instance_id()
            && app.doc.path.as_deref() == Some(self.path.as_path())
    }
    pub fn matches(&self, app: &EditorApp) -> bool {
        self.same_document(app) && self.epoch == app.doc.editor.identity_epoch()
    }
    /// Ordinary edits retain authority; Undo/Redo invalidate an earlier capture
    /// epoch. Only an explicit refresh of this still-owned document can recapture
    /// it. Replacement or Save As can never silently bind another take.
    pub fn refresh(&self, app: &EditorApp) -> Result<Self> {
        if !self.same_document(app) {
            return Err(WorkspaceError::WrongOwner);
        }
        admission::ready(app, false)?;
        admission::project(app.root_project())?;
        let mut refreshed = self.clone();
        refreshed.epoch = app.doc.editor.identity_epoch();
        Ok(refreshed)
    }
    pub fn snapshot(&self, app: &EditorApp) -> Result<Project> {
        if !self.matches(app) {
            return Err(WorkspaceError::WrongOwner);
        }
        admission::ready(app, false)?;
        admission::project(app.root_project())?;
        Ok(app.root_project().clone())
    }
    /// Actual one-step project edit, never an export-only canvas override. Undo
    /// recovers the earlier source state and can select its known stored version.
    pub fn apply_canvas(
        &self,
        app: &mut EditorApp,
        canvas: [u32; 2],
        fps: FrameRate,
        sample_rate: u32,
    ) -> Result<bool> {
        if !self.matches(app) {
            return Err(WorkspaceError::WrongOwner);
        }
        admission::ready(app, false)?;
        admission::settings(canvas, fps, sample_rate)?;
        admission::project(app.root_project())?;
        let previous = &app.root_project().settings;
        if previous.canvas == canvas
            && previous.frame_rate == fps
            && previous.sample_rate == sample_rate
        {
            return Ok(false);
        }
        app.doc
            .editor
            .apply_root_edit(&ct_i18n::tr("take-session-rerender"), |project| {
                project.settings.canvas = canvas;
                project.settings.frame_rate = fps;
                project.settings.sample_rate = sample_rate;
                Ok(())
            })
            .map_err(WorkspaceError::Edit)?;
        Ok(true)
    }
}
