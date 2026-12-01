//! Undo/redo by snapshots.
//!
//! Projects hold only metadata (no media data), so a full snapshot per edit is small
//! and makes every operation undoable without per-operation inverse logic.

use crate::project::Project;

#[derive(Debug, Clone)]
struct Entry {
    /// Stays with the step when it is undone and redone (see [`Editor::undo_id`]).
    id: u64,
    label: String,
    project: Project,
    /// Runtime identity of this stored snapshot, independent of the command ID.
    state: u64,
}

/// The current project plus its undo and redo stacks. Every step is retained for
/// the session; recording a new edit only discards the abandoned redo branch.
#[derive(Debug, Clone)]
pub struct Editor {
    project: Project,
    undo: Vec<Entry>,
    redo: Vec<Entry>,
    /// Monotonic invalidation counter for rendering and autosave, including undo.
    revision: u64,
    /// History states retain identity when traversed; branches get fresh IDs.
    state: u64,
    saved_state: u64,
    last_state: u64,
    /// Id of the latest undo step recorded.
    last_id: u64,
}

impl Editor {
    pub fn new(project: Project) -> Self {
        Self {
            project,
            undo: Vec::new(),
            redo: Vec::new(),
            revision: 0,
            state: 0,
            saved_state: 0,
            last_state: 0,
            last_id: 0,
        }
    }

    pub fn project(&self) -> &Project {
        &self.project
    }

    /// Applies an edit. The edit runs on a copy; on error nothing changes and no undo
    /// step is recorded.
    pub fn apply<T, E>(
        &mut self,
        label: &str,
        edit: impl FnOnce(&mut Project) -> Result<T, E>,
    ) -> Result<T, E> {
        let mut next = self.project.clone();
        let result = edit(&mut next)?;
        if next != self.project {
            let previous = std::mem::replace(&mut self.project, next);
            self.record(label.to_owned(), previous, self.state);
            self.advance_state();
            self.revision += 1;
        }
        Ok(result)
    }

    /// Records a new undo step back to `project`; the redo steps are gone.
    fn record(&mut self, label: String, project: Project, state: u64) {
        self.last_id += 1;
        self.undo.push(Entry {
            id: self.last_id,
            label,
            project,
            state,
        });
        self.redo.clear();
    }

    /// Changes that should not be undoable on their own (e.g. continuous drags):
    /// call [`Editor::begin_gesture`] first and apply changes with this method.
    pub fn apply_untracked(&mut self, edit: impl FnOnce(&mut Project)) {
        // Only a clean state needs a snapshot to distinguish a no-op from the
        // first change after saving. Subsequent drag frames allocate no extra
        // snapshot; end/cancel already compare with the gesture's starting copy.
        let saved = (!self.is_dirty()).then(|| self.project.clone());
        edit(&mut self.project);
        if saved.as_ref() == Some(&self.project) {
            return;
        }
        self.advance_state();
        self.revision += 1;
    }

    fn advance_state(&mut self) {
        self.last_state += 1;
        self.state = self.last_state;
    }

    /// Records an undo step for a gesture that will modify the project through
    /// [`Editor::apply_untracked`]. Returns a token to finish the gesture.
    pub fn begin_gesture(&mut self, label: &str) -> Gesture {
        Gesture {
            label: label.to_owned(),
            before: self.project.clone(),
            before_state: self.state,
        }
    }

    /// Finishes a gesture: records one undo step if anything changed.
    pub fn end_gesture(&mut self, gesture: Gesture) {
        if gesture.before != self.project {
            self.record(gesture.label, gesture.before, gesture.before_state);
        } else {
            self.restore_gesture_state(gesture.before_state, true);
        }
    }

    /// Takes the undo steps recorded after step `since` (`None`: all of them) back as
    /// a gesture labelled `label`, so that they and the changes that follow become one
    /// step (a click and the double-click it began). Without such steps, or when
    /// `since` is no longer in the history, the gesture begins at the project as it is.
    /// The redo steps stay.
    pub fn reopen_gesture(&mut self, since: Option<u64>, label: &str) -> Gesture {
        let kept = match since {
            None => Some(0),
            Some(id) => self.undo.iter().position(|e| e.id == id).map(|i| i + 1),
        };
        match kept {
            Some(kept) if kept < self.undo.len() => {
                let first = self
                    .undo
                    .drain(kept..)
                    .next()
                    .expect("a step after `since`");
                Gesture {
                    label: label.to_owned(),
                    before: first.project,
                    before_state: first.state,
                }
            }
            _ => self.begin_gesture(label),
        }
    }

    /// Reverts an unfinished gesture.
    pub fn cancel_gesture(&mut self, gesture: Gesture) {
        let unchanged = self.project == gesture.before;
        self.restore_gesture_state(gesture.before_state, unchanged);
        self.project = gesture.before;
        self.revision += 1;
    }

    fn restore_gesture_state(&mut self, before: u64, unchanged: bool) {
        // Saving a returned-to-start drag saves the same snapshot under a new
        // transient ID. Canonicalize that alias as well. A saved intermediate
        // value that differs from the restored start must remain dirty.
        if unchanged && !self.is_dirty() {
            self.saved_state = before;
        }
        self.state = before;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|e| e.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|e| e.label.as_str())
    }

    /// Identifies the step [`Editor::undo`] would revert, so that callers can keep
    /// state of their own with it; a step keeps its id when it is undone and redone.
    pub fn undo_id(&self) -> Option<u64> {
        self.undo.last().map(|e| e.id)
    }

    /// Identifies the step [`Editor::redo`] would restore (see [`Editor::undo_id`]).
    pub fn redo_id(&self) -> Option<u64> {
        self.redo.last().map(|e| e.id)
    }

    pub fn undo(&mut self) -> bool {
        let Some(entry) = self.undo.pop() else {
            return false;
        };
        let current = std::mem::replace(&mut self.project, entry.project);
        let state = std::mem::replace(&mut self.state, entry.state);
        self.redo.push(Entry {
            project: current,
            state,
            ..entry
        });
        self.revision += 1;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(entry) = self.redo.pop() else {
            return false;
        };
        let current = std::mem::replace(&mut self.project, entry.project);
        let state = std::mem::replace(&mut self.state, entry.state);
        self.undo.push(Entry {
            project: current,
            state,
            ..entry
        });
        self.revision += 1;
        true
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn is_dirty(&self) -> bool {
        self.state != self.saved_state
    }

    pub fn mark_saved(&mut self) {
        self.saved_state = self.state;
    }
}

/// An in-progress gesture (see [`Editor::begin_gesture`]).
#[derive(Debug)]
pub struct Gesture {
    label: String,
    before: Project,
    before_state: u64,
}

impl Gesture {
    /// The project as it was when the gesture began.
    pub fn before(&self) -> &Project {
        &self.before
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::Time;
    use crate::timeline::{Clip, ClipId, ClipSource, EditError};

    fn still(start: f64) -> Clip {
        Clip {
            id: ClipId(0),
            start: Time::from_seconds(start),
            duration: Time::from_seconds(1.0),
            source: ClipSource::Color([0, 0, 0, 255]),
            source_in: Time::ZERO,
            source_len: None,
            speed: Default::default(),
            link: None,
            sync_group: None,
            edit_link: None,
            auto_sync_disabled: false,
            name: None,
            markers: Vec::new(),
            timed_layout: None,
            transform: Default::default(),
            audio: Default::default(),
            transitions: Default::default(),
            cursor: Default::default(),
            effects: Default::default(),
        }
    }

    #[test]
    fn undo_redo_cycle() {
        let mut editor = Editor::new(Project::default());
        assert!(!editor.is_dirty());
        let a = editor
            .apply("Add", |p| p.timeline.insert_clip(0, still(0.0)))
            .unwrap();
        editor
            .apply("Add", |p| p.timeline.insert_clip(0, still(2.0)))
            .unwrap();
        assert!(editor.is_dirty());
        assert_eq!(editor.project().timeline.tracks[0].clips.len(), 2);
        assert!(editor.undo());
        assert_eq!(editor.project().timeline.tracks[0].clips.len(), 1);
        assert_eq!(editor.redo_label(), Some("Add"));
        assert!(editor.redo());
        assert_eq!(editor.project().timeline.tracks[0].clips.len(), 2);
        // A new edit clears the redo stack.
        editor.undo();
        editor
            .apply("Delete", |p| p.timeline.delete_clips(&[a]))
            .unwrap();
        assert!(!editor.can_redo());
        assert!(editor.project().timeline.tracks[0].clips.is_empty());
    }

    #[test]
    fn failed_edits_change_nothing() {
        let mut editor = Editor::new(Project::default());
        editor
            .apply("Add", |p| p.timeline.insert_clip(0, still(0.0)))
            .unwrap();
        let before = editor.project().clone();
        let result = editor.apply("Overlap", |p| {
            p.timeline.insert_clip(1, still(0.0))?;
            p.timeline.insert_clip(0, still(0.5))
        });
        assert_eq!(result, Err(EditError::Overlap));
        assert_eq!(editor.project(), &before, "partial changes are discarded");
        assert_eq!(editor.undo_label(), Some("Add"));
    }

    #[test]
    fn gestures_record_one_step() {
        let mut editor = Editor::new(Project::default());
        let id = editor
            .apply("Add", |p| p.timeline.insert_clip(0, still(0.0)))
            .unwrap();
        let gesture = editor.begin_gesture("Move");
        for step in 1..=5 {
            editor.apply_untracked(|p| {
                p.timeline.tracks[0].clips[0].start = Time::from_seconds(step as f64);
            });
        }
        editor.end_gesture(gesture);
        assert_eq!(
            editor.project().timeline.clip(id).unwrap().start,
            Time::from_seconds(5.0)
        );
        editor.undo();
        assert_eq!(
            editor.project().timeline.clip(id).unwrap().start,
            Time::ZERO
        );
    }

    #[test]
    fn steps_keep_their_ids_through_undo_and_redo() {
        let mut editor = Editor::new(Project::default());
        assert_eq!((editor.undo_id(), editor.redo_id()), (None, None));
        editor
            .apply("Add", |p| p.timeline.insert_clip(0, still(0.0)))
            .unwrap();
        let first = editor.undo_id().unwrap();
        let gesture = editor.begin_gesture("Move");
        editor.apply_untracked(|p| p.timeline.tracks[0].clips[0].start = Time::from_seconds(1.0));
        editor.end_gesture(gesture);
        let second = editor.undo_id().unwrap();
        assert_ne!(first, second);
        editor.undo();
        assert_eq!(
            (editor.undo_id(), editor.redo_id()),
            (Some(first), Some(second))
        );
        editor.redo();
        assert_eq!((editor.undo_id(), editor.redo_id()), (Some(second), None));
        // A new step after an undo gets an id of its own.
        editor.undo();
        editor
            .apply("Add", |p| p.timeline.insert_clip(0, still(4.0)))
            .unwrap();
        assert!(![first, second].contains(&editor.undo_id().unwrap()));
    }

    #[test]
    fn reopened_steps_and_the_next_change_are_one_step() {
        let mut editor = Editor::new(Project::default());
        let id = editor
            .apply("Add", |p| p.timeline.insert_clip(0, still(0.0)))
            .unwrap();
        let added = editor.project().clone();
        let since = editor.undo_id();
        let start = |editor: &Editor| editor.project().timeline.clip(id).unwrap().start;
        editor
            .apply("Move", |p| {
                p.timeline.move_clips(&[id], Time::from_seconds(2.0), 0)
            })
            .unwrap();
        let gesture = editor.reopen_gesture(since, "Reset");
        assert_eq!(gesture.before(), &added);
        assert_eq!(
            start(&editor),
            Time::from_seconds(2.0),
            "the steps stay applied"
        );
        editor.apply_untracked(|p| p.timeline.tracks[0].clips[0].start = Time::from_seconds(5.0));
        editor.end_gesture(gesture);
        assert_eq!(editor.undo_label(), Some("Reset"));
        editor.undo();
        assert_eq!(
            start(&editor),
            Time::ZERO,
            "one step back to before the move"
        );
        assert_eq!(editor.undo_label(), Some("Add"));
        // Nothing recorded since: the gesture starts at the project as it is.
        editor.redo();
        let gesture = editor.reopen_gesture(editor.undo_id(), "Reset");
        assert_eq!(gesture.before(), editor.project());
        assert_eq!(editor.undo_label(), Some("Reset"));
    }

    #[test]
    fn dirty_tracking() {
        let mut editor = Editor::new(Project::default());
        editor
            .apply("Add", |p| p.timeline.insert_clip(0, still(0.0)))
            .unwrap();
        editor.mark_saved();
        assert!(!editor.is_dirty());
        editor.undo();
        assert!(editor.is_dirty());
        editor.redo();
        // Cache revision moves on, but the saved history state is restored.
        assert!(!editor.is_dirty());
    }

    #[test]
    fn undo_keeps_the_first_clip_after_many_insertions() {
        let mut editor = Editor::new(Project::default());
        for i in 0..220 {
            editor
                .apply("Add", |p| p.timeline.insert_clip(0, still(i as f64 * 2.0)))
                .unwrap();
        }
        let mut steps = 0;
        while editor.undo() {
            steps += 1;
        }
        assert_eq!(steps, 220);
        assert!(editor.project().timeline.tracks[0].clips.is_empty());
    }
}
