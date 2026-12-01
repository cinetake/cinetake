//! A focused timeline view backed by one immediately updated root undo history.
//!
//! Existing tools edit a Project so that its media table and settings remain shared.
//! Only its timeline is projected into a group. No child document or deferred commit
//! exists: saving and undo always read the complete root project.

use ct_model::{ClipId, Editor, Project};
use std::sync::Arc;

/// Runtime ownership, deliberately separate from reusable history counters.
#[derive(Debug, Clone)]
pub(crate) struct EditorOwner(Arc<()>);
impl PartialEq for EditorOwner {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for EditorOwner {}

#[derive(Debug)]
pub struct ScopedEditor {
    owner: EditorOwner,
    root: Editor,
    path: Vec<ClipId>,
    view: Option<Project>,
    navigation_revision: u64,
    identity_epoch: u64,
}

impl Clone for ScopedEditor {
    fn clone(&self) -> Self {
        Self {
            owner: EditorOwner(Arc::new(())),
            root: self.root.clone(),
            path: self.path.clone(),
            view: self.view.clone(),
            navigation_revision: self.navigation_revision,
            identity_epoch: self.identity_epoch,
        }
    }
}

#[derive(Debug)]
pub struct Gesture {
    root: ct_model::Gesture,
    view: Option<Project>,
}

impl Gesture {
    pub fn before(&self) -> &Project {
        self.view.as_ref().unwrap_or_else(|| self.root.before())
    }
}

fn focused(root: &Project, path: &[ClipId]) -> Project {
    let mut view = root.clone();
    if !path.is_empty() {
        view.reserve_media_ids(&root.media_id_reservations());
        view.timeline = root
            .timeline
            .at_path(path)
            .expect("valid group path")
            .clone();
        view.settings.canvas = root
            .timeline
            .canvas_at_path(path, root.settings.canvas)
            .expect("valid group canvas");
    }
    view
}

fn merge(root: &mut Project, mut view: Project, path: &[ClipId]) {
    if !path.is_empty() {
        let inherited = root
            .timeline
            .canvas_at_path(path, root.settings.canvas)
            .expect("valid group canvas");
        let canvas = view.settings.canvas;
        view.settings.canvas = root.settings.canvas;
        let child = std::mem::replace(&mut view.timeline, root.timeline.clone());
        *view.timeline.at_path_mut(path).expect("valid group path") = child;
        if canvas != inherited {
            let (&id, parent) = path.split_last().expect("nonempty group path");
            let timeline = view.timeline.at_path_mut(parent).expect("valid parent");
            let at = timeline.find(id).expect("valid group");
            if let ct_model::ClipSource::Group(group) =
                &mut timeline.tracks[at.track].clips[at.index].source
            {
                group.canvas = Some(canvas);
            }
        }
        view.timeline.refresh_group_lengths();
    }
    *root = view;
}

impl ScopedEditor {
    pub fn new(project: Project) -> Self {
        Self {
            owner: EditorOwner(Arc::new(())),
            root: Editor::new(project),
            path: Vec::new(),
            view: None,
            navigation_revision: 0,
            identity_epoch: 0,
        }
    }

    pub(crate) fn owner(&self) -> EditorOwner {
        self.owner.clone()
    }

    pub fn project(&self) -> &Project {
        self.view.as_ref().unwrap_or_else(|| self.root.project())
    }

    pub fn root_project(&self) -> &Project {
        self.root.project()
    }

    pub fn path(&self) -> &[ClipId] {
        &self.path
    }

    /// Local edits belong to every enclosing group track. Root-level metadata can
    /// still be changed through the explicit whole-project command path.
    pub fn is_scope_locked(&self) -> bool {
        let mut timeline = &self.root.project().timeline;
        for id in &self.path {
            let Some(at) = timeline.find(*id) else {
                return true;
            };
            let track = &timeline.tracks[at.track];
            if track.locked {
                return true;
            }
            let ct_model::ClipSource::Group(group) = &track.clips[at.index].source else {
                return true;
            };
            timeline = &group.timeline;
        }
        false
    }

    /// Navigation changes only the view, and never dirties the project or records a
    /// command. Callers finish live edits before navigating.
    pub fn focus(&mut self, path: Vec<ClipId>) -> bool {
        if self.path == path || self.root.project().timeline.at_path(&path).is_none() {
            return false;
        }
        self.path = path;
        self.navigation_revision += 1;
        self.refresh();
        true
    }

    fn refresh(&mut self) {
        while self.root.project().timeline.at_path(&self.path).is_none() {
            self.path.pop();
        }
        self.view = (!self.path.is_empty()).then(|| focused(self.root.project(), &self.path));
    }

    pub fn apply<T, E>(
        &mut self,
        label: &str,
        edit: impl FnOnce(&mut Project) -> Result<T, E>,
    ) -> Result<T, E> {
        let path = &self.path;
        let result = self.root.apply(label, |root| {
            let mut view = focused(root, path);
            let result = edit(&mut view)?;
            merge(root, view, path);
            Ok(result)
        });
        self.refresh();
        result
    }

    pub fn apply_untracked(&mut self, edit: impl FnOnce(&mut Project)) {
        if self.is_scope_locked() {
            return;
        }
        let path = &self.path;
        self.root.apply_untracked(|root| {
            let mut view = focused(root, path);
            edit(&mut view);
            merge(root, view, path);
        });
        self.refresh();
    }

    /// Explicit root metadata edits are independent of locks on the focused scope.
    pub(crate) fn apply_root_untracked(&mut self, edit: impl FnOnce(&mut Project)) {
        self.root.apply_untracked(edit);
        self.refresh();
    }

    /// User commands may insert nested groups (including Paste and library assets).
    /// Validate the merged root, so the nesting bound also includes open ancestors.
    pub fn apply_edit<T>(
        &mut self,
        label: &str,
        edit: impl FnOnce(&mut Project) -> ct_model::EditResult<T>,
    ) -> ct_model::EditResult<T> {
        if self.is_scope_locked() {
            return Err(ct_model::EditError::Locked);
        }
        let path = &self.path;
        let result = self.root.apply(label, |root| {
            let mut view = focused(root, path);
            let result = edit(&mut view)?;
            merge(root, view, path);
            root.timeline
                .validate()
                .map_err(ct_model::EditError::UnsupportedGroup)?;
            Ok(result)
        });
        self.refresh();
        result
    }

    /// Edits shared project state while retaining the currently focused timeline.
    pub fn apply_root_edit<T>(
        &mut self,
        label: &str,
        edit: impl FnOnce(&mut Project) -> ct_model::EditResult<T>,
    ) -> ct_model::EditResult<T> {
        let result = self.root.apply(label, |root| {
            let result = edit(root)?;
            root.timeline
                .validate()
                .map_err(ct_model::EditError::UnsupportedGroup)?;
            Ok(result)
        });
        self.refresh();
        result
    }

    fn gesture(&self, root: ct_model::Gesture) -> Gesture {
        let view = (!self.path.is_empty()).then(|| focused(root.before(), &self.path));
        Gesture { root, view }
    }

    pub fn begin_gesture(&mut self, label: &str) -> Gesture {
        let root = self.root.begin_gesture(label);
        self.gesture(root)
    }

    pub fn reopen_gesture(&mut self, since: Option<u64>, label: &str) -> Gesture {
        let root = self.root.reopen_gesture(since, label);
        self.gesture(root)
    }

    pub fn end_gesture(&mut self, gesture: Gesture) {
        self.root.end_gesture(gesture.root);
    }

    pub fn cancel_gesture(&mut self, gesture: Gesture) {
        self.identity_epoch += 1;
        self.root.cancel_gesture(gesture.root);
        self.refresh();
    }

    pub fn undo(&mut self) -> bool {
        let changed = self.root.undo();
        if changed {
            self.identity_epoch += 1;
        }
        self.refresh();
        changed
    }

    pub fn redo(&mut self) -> bool {
        let changed = self.root.redo();
        if changed {
            self.identity_epoch += 1;
        }
        self.refresh();
        changed
    }

    pub fn can_undo(&self) -> bool {
        self.root.can_undo()
    }
    pub fn can_redo(&self) -> bool {
        self.root.can_redo()
    }
    pub fn undo_label(&self) -> Option<&str> {
        self.root.undo_label()
    }
    pub fn redo_label(&self) -> Option<&str> {
        self.root.redo_label()
    }
    pub fn undo_id(&self) -> Option<u64> {
        self.root.undo_id()
    }
    pub fn redo_id(&self) -> Option<u64> {
        self.root.redo_id()
    }
    pub fn revision(&self) -> u64 {
        self.root.revision() + self.navigation_revision
    }
    /// History rewinds can recycle serialized IDs; ordinary edits retain targets.
    pub fn identity_epoch(&self) -> u64 {
        self.identity_epoch
    }
    pub fn is_dirty(&self) -> bool {
        self.root.is_dirty()
    }
    pub fn mark_saved(&mut self) {
        self.root.mark_saved();
    }
}

#[cfg(test)]
mod locking_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod media_id_tests;
