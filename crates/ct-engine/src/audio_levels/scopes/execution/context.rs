use std::sync::Arc;

use ct_model::{ClipSource, Project};

use super::SourceKey;

/// Private proof tying a materialized context to its actual manifest and scope.
pub(crate) struct LocalContext {
    owner: Arc<super::super::ScopeManifest>,
    scope: Vec<ct_model::ClipId>,
    project: Arc<Project>,
}

impl LocalContext {
    pub fn new(
        owner: Arc<super::super::ScopeManifest>,
        key: &SourceKey,
    ) -> Result<Self, super::ExecutionError> {
        if owner
            .sources()
            .binary_search_by(|source| source.key.cmp(key))
            .is_err()
        {
            return Err(super::ExecutionError::UnadmittedSource(key.clone()));
        }
        Ok(Self {
            project: project(owner.project(), key),
            scope: scope(key).to_vec(),
            owner,
        })
    }

    pub fn for_source(
        &self,
        owner: &Arc<super::super::ScopeManifest>,
        key: &SourceKey,
    ) -> Result<Arc<Project>, super::ExecutionError> {
        if !Arc::ptr_eq(owner, &self.owner) || self.scope != scope(key) {
            return Err(super::ExecutionError::MismatchedRequest);
        }
        Ok(self.project.clone())
    }
}

pub(in crate::audio_levels::scopes) fn scope(key: &SourceKey) -> &[ct_model::ClipId] {
    match key {
        SourceKey::Composition => &[],
        SourceKey::LocalTrack { scope, .. } => scope,
    }
}

/// Called only after the key was found in an immutable, validated manifest.
pub(super) fn project(root: &Arc<Project>, key: &SourceKey) -> Arc<Project> {
    let SourceKey::LocalTrack { scope, .. } = key else {
        return root.clone();
    };
    let (_, parents) = super::super::clock::owner(root, scope)
        .expect("an admitted source has a valid immutable scope");
    let Some(last) = parents.last() else {
        return root.clone();
    };
    let ClipSource::Group(group) = &last.source else {
        unreachable!("scope owners contain only groups");
    };
    let canvas = parents.iter().fold(root.settings.canvas, |canvas, parent| {
        let ClipSource::Group(group) = &parent.source else {
            unreachable!("scope owners contain only groups");
        };
        group.canvas.unwrap_or(canvas)
    });
    // Materialize only the final complete timeline. Unselected tracks can drive
    // local sidechains; ancestor wrapper processing does not belong to this bus.
    let mut child = crate::nested::child_project(root, group);
    child.settings.canvas = canvas;
    Arc::new(child)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_model::{Clip, ClipId, ClipSource, Group, Time, Timeline, TrackId};

    fn group(parent: &mut Timeline, child: Timeline, canvas: Option<[u32; 2]>) -> ClipId {
        let mut value = Group::new(child);
        value.canvas = canvas;
        parent
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(1.0),
                    ClipSource::Group(Box::new(value)),
                    Time::ZERO,
                    Some(Time::from_seconds(1.0)),
                ),
            )
            .unwrap()
    }

    #[test]
    fn root_contexts_share_the_exact_project() {
        let root = Arc::new(Project::default());
        for key in [
            SourceKey::Composition,
            SourceKey::LocalTrack {
                scope: vec![],
                track: TrackId(1),
            },
        ] {
            assert!(Arc::ptr_eq(&project(&root, &key), &root));
        }
    }

    #[test]
    fn child_context_keeps_every_track_and_inherits_deepest_canvas_without_mutating_root() {
        for final_canvas in [None, Some([90, 70])] {
            let mut child = Timeline::with_tracks(3);
            child.tracks[1].name = Some("sidechain".into());
            child.tracks[1].hidden = true;
            let expected = child.clone();
            let mut middle = Timeline::with_tracks(1);
            let inner = group(&mut middle, child, final_canvas);
            let mut value = Project::default();
            value.settings.canvas = [100, 100];
            value.settings.frame_rate = ct_model::FrameRate::FPS_59_94;
            value.settings.sample_rate = 44_100;
            value.settings.watermark = Some(Default::default());
            let outer = group(&mut value.timeline, middle, Some([80, 60]));
            let root = Arc::new(value);
            let original = root.as_ref().clone();
            let context = project(
                &root,
                &SourceKey::LocalTrack {
                    scope: vec![outer, inner],
                    track: expected.tracks[0].id,
                },
            );
            assert!(!Arc::ptr_eq(&context, &root));
            assert_eq!(context.timeline, expected);
            assert_eq!(context.settings.canvas, final_canvas.unwrap_or([80, 60]));
            assert_eq!(context.settings.frame_rate, root.settings.frame_rate);
            assert_eq!(context.settings.sample_rate, root.settings.sample_rate);
            assert_eq!(context.settings.background, [0; 4]);
            assert!(context.settings.watermark.is_none());
            assert_eq!(root.as_ref(), &original);
        }
    }
}
