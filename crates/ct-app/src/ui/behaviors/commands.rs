//! Revalidated behavior-row targets, including duplicate kinds and phases.
use crate::{app::EditorApp, ui::properties::commands::selected_clip};
use ct_model::{
    ClipId, EditError,
    behavior::{BehaviorKind, BehaviorPhase},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Command {
    document: u64,
    revision: u64,
    clip: ClipId,
    index: usize,
    kind: BehaviorKind,
    phase: BehaviorPhase,
}

impl Command {
    pub fn capture(app: &EditorApp, clip: ClipId, index: usize) -> Option<Self> {
        let behavior = app
            .project()
            .timeline
            .clip(clip)?
            .transform
            .behaviors
            .get(index)?;
        Some(Self {
            document: app.doc.instance_id(),
            revision: app.doc.editor.revision(),
            clip,
            index,
            kind: behavior.kind,
            phase: behavior.phase,
        })
    }
    pub fn for_selection(app: &EditorApp) -> Vec<Self> {
        let [id] = app.state.selection.as_slice() else {
            return Vec::new();
        };
        let Some(clip) = app.project().timeline.clip(*id) else {
            return Vec::new();
        };
        (0..clip.transform.behaviors.len())
            .filter_map(|index| Self::capture(app, *id, index))
            .collect()
    }
    pub fn stable_id(self) -> String {
        format!(
            "behavior.remove.{}.{}.{}.{}",
            self.document, self.revision, self.clip.0, self.index
        )
    }
    pub fn label(self) -> String {
        ct_i18n::tr!(
            "palette-behavior-remove",
            kind = ct_i18n::tr(self.kind.label()),
            phase = ct_i18n::tr(self.phase.label()),
            index = (self.index + 1) as i64
        )
    }
    pub fn enabled(self, app: &EditorApp) -> bool {
        self.document == app.doc.instance_id()
            && self.revision == app.doc.editor.revision()
            && selected_clip(app).is_some_and(|clip| {
                clip.id == self.clip
                    && clip.source.has_video()
                    && clip
                        .transform
                        .behaviors
                        .get(self.index)
                        .is_some_and(|behavior| {
                            behavior.kind == self.kind && behavior.phase == self.phase
                        })
            })
    }
    pub fn execute(self, app: &mut EditorApp) {
        if !self.enabled(app) {
            return;
        }
        app.finish_live_edit();
        if !self.enabled(app) {
            return;
        }
        app.edit(&self.label(), |project| {
            let at = project
                .timeline
                .find(self.clip)
                .ok_or(EditError::NotFound)?;
            project.timeline.tracks[at.track].clips[at.index]
                .transform
                .behaviors
                .remove(self.index);
            Ok(())
        });
    }
}
