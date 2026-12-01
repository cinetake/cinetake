//! One immutable selected-clip presentation snapshot, never a model substitute.
//!
//! Reuse compares the complete live Clip even when numeric generations match:
//! callers can replace the public document editor with an equal-numbered one.
//! This avoids idle payload copies, not input-sized comparisons, retained bytes,
//! or the cost of first selection and continuous edits.

use std::sync::Arc;

use ct_model::{Clip, ClipId};

use crate::app::EditorApp;

#[derive(Default)]
pub(crate) struct State {
    selected: Option<Snapshot>,
}

struct Snapshot {
    document: u64,
    epoch: u64,
    revision: u64,
    path: Vec<ClipId>,
    clip: Arc<Clip>,
}

impl Snapshot {
    fn owns(&self, app: &EditorApp) -> bool {
        self.document == app.doc.instance_id()
            && self.epoch == app.doc.editor.identity_epoch()
            && self.revision == app.doc.editor.revision()
            && self.path == app.doc.editor.path()
            && app.state.selection.as_slice() == [self.clip.id]
            && app.project().timeline.clip(self.clip.id).is_some()
    }
}

fn visible(app: &EditorApp) -> bool {
    #[cfg(windows)]
    if app.recording.is_some() {
        return false;
    }
    app.settings.show_properties
        && !app.state.fullscreen_preview.owns_frame()
        && !app.state.recorder_region.owns_frame()
}

/// Called around the complete app frame, including early-return modes and commands.
pub(crate) fn retire(app: &mut EditorApp) {
    if !visible(app)
        || app
            .properties_snapshot
            .selected
            .as_ref()
            .is_some_and(|snapshot| !snapshot.owns(app))
    {
        app.properties_snapshot.selected = None;
    }
}

pub(super) fn get(app: &mut EditorApp, id: ClipId) -> Option<Arc<Clip>> {
    retire(app);
    if !visible(app) || app.state.selection.as_slice() != [id] {
        return None;
    }
    let clip = app.project().timeline.clip(id)?;
    if let Some(snapshot) = &app.properties_snapshot.selected
        && snapshot.clip.as_ref() == clip
    {
        return Some(Arc::clone(&snapshot.clip));
    }
    // Capture the generation BEFORE any widget runs. A later control can mutate
    // the model during this pass; never stamp this old value with its new revision.
    let snapshot = Snapshot {
        document: app.doc.instance_id(),
        epoch: app.doc.editor.identity_epoch(),
        revision: app.doc.editor.revision(),
        path: app.doc.editor.path().to_vec(),
        clip: Arc::new(clip.clone()),
    };
    let clip = Arc::clone(&snapshot.clip);
    app.properties_snapshot.selected = Some(snapshot);
    Some(clip)
}

#[cfg(test)]
mod tests;
