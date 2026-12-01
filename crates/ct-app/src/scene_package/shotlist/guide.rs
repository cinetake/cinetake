//! Session-only recording guide for an already admitted shotlist-meta-1 manifest.
//! No project edits, media decoding, take ledger or recording commands live here.
#[cfg(test)]
use super::manifest::Canvas;
use super::manifest::{Manifest, Scene, Shot};
use std::{collections::BTreeMap, sync::Arc};

mod compare;
pub(in crate::scene_package::shotlist) mod panel;
#[cfg(test)]
mod tests;
mod text;

pub(in crate::scene_package::shotlist) use compare::UpdateDecision;
#[cfg(test)]
use compare::{Field, RevisedShot, Subject, UpdateDelta, UpdateRefusal};
pub(in crate::scene_package) use text::display_text;

pub(in crate::scene_package::shotlist) struct Guide {
    manifest: Arc<Manifest>,
    ordered: Vec<usize>,
    scenes: BTreeMap<String, usize>,
    selected: Option<usize>,
}

/// Opaque identities and the target canvas captured for a future recording owner.
/// This is not a take, does not start capture, and is never rebound by a guide update.
#[derive(Clone, Debug)]
#[cfg(test)]
pub(in crate::scene_package::shotlist) struct BindingSnapshot {
    pub package_id: String,
    pub project_ref: String,
    pub origin_revision: String,
    pub shot_id: String,
    pub shot_revision: String,
    pub canvas: Canvas,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg(test)]
pub(in crate::scene_package::shotlist) enum BindingStatus {
    Current,
    Revised { current_revision: String },
    Removed,
    OtherProject,
}

impl Guide {
    /// The caller admits the entire archive first, including inventory/hash checks.
    pub fn new(manifest: Arc<Manifest>) -> Self {
        let mut ordered: Vec<_> = (0..manifest.shots.len()).collect();
        ordered.sort_by_key(|index| manifest.shots[*index].order);
        let scenes = manifest
            .scenes
            .iter()
            .enumerate()
            .map(|(index, scene)| (scene.id.clone(), index))
            .collect();
        let selected = (!ordered.is_empty()).then_some(0);
        Self {
            manifest,
            ordered,
            scenes,
            selected,
        }
    }
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }
    pub(super) fn content_key(&self) -> [u8; 32] {
        compare::content_key(&self.manifest)
    }
    pub fn len(&self) -> usize {
        self.ordered.len()
    }
    pub fn is_empty(&self) -> bool {
        self.ordered.is_empty()
    }
    pub fn selected_index(&self) -> Option<usize> {
        self.selected
    }
    pub fn shot_at(&self, index: usize) -> Option<&Shot> {
        self.ordered.get(index).map(|at| &self.manifest.shots[*at])
    }
    pub fn selected_shot(&self) -> Option<&Shot> {
        self.selected.and_then(|index| self.shot_at(index))
    }
    pub fn scene_for(&self, shot: &Shot) -> Option<&Scene> {
        shot.scene_id
            .as_ref()
            .and_then(|id| self.scenes.get(id))
            .map(|index| &self.manifest.scenes[*index])
    }
    pub fn select(&mut self, id: &str) -> bool {
        let Some(index) = self
            .ordered
            .iter()
            .position(|at| self.manifest.shots[*at].id == id)
        else {
            return false;
        };
        if self.selected == Some(index) {
            return false;
        }
        self.selected = Some(index);
        true
    }
    pub fn decision(&self, candidate: &Manifest) -> UpdateDecision {
        compare::decision(&self.manifest, candidate)
    }
    /// Revalidate against the current guide at confirmation time. Refusal, separate
    /// project and exact no-op leave the original raw manifest/selection untouched.
    pub fn apply_confirmed(&mut self, candidate: Arc<Manifest>) -> UpdateDecision {
        let decision = self.decision(&candidate);
        if matches!(&decision, UpdateDecision::Update(_)) {
            let selected = self.selected_shot().map(|shot| shot.id.clone());
            let mut replacement = Self::new(candidate);
            if let Some(id) = selected {
                replacement.select(&id);
            }
            *self = replacement;
        }
        decision
    }
    #[cfg(test)]
    pub fn binding_snapshot(&self) -> Option<BindingSnapshot> {
        let shot = self.selected_shot()?;
        Some(BindingSnapshot {
            package_id: self.manifest.package_id.clone(),
            project_ref: self.manifest.project_ref.clone(),
            origin_revision: self.manifest.revision.clone(),
            shot_id: shot.id.clone(),
            shot_revision: shot.revision.clone(),
            canvas: self.manifest.canvas.clone(),
        })
    }
    #[cfg(test)]
    pub fn binding_status(&self, binding: &BindingSnapshot) -> BindingStatus {
        if binding.project_ref != self.manifest.project_ref {
            return BindingStatus::OtherProject;
        }
        match self
            .manifest
            .shots
            .iter()
            .find(|shot| shot.id == binding.shot_id)
        {
            None => BindingStatus::Removed,
            Some(shot) if shot.revision == binding.shot_revision => BindingStatus::Current,
            Some(shot) => BindingStatus::Revised {
                current_revision: shot.revision.clone(),
            },
        }
    }
    /// The controller can use these complete fields with its existing optional
    /// font loader before showing the selected shot in a different UI language.
    pub fn selected_text(&self) -> impl Iterator<Item = &str> {
        let shot = self.selected_shot();
        [
            shot.map(|s| s.title.as_str()),
            shot.map(|s| s.instruction.as_str()),
            shot.and_then(|s| s.narration_text.as_deref()),
            shot.and_then(|s| self.scene_for(s))
                .and_then(|s| s.title.as_deref()),
        ]
        .into_iter()
        .flatten()
    }
}
