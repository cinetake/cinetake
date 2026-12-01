//! Bounded raw behavior metadata, without validating or sampling legacy progress.
use super::{
    ClipBehaviorInfo, ClipBehaviorProgress, ClipBehaviors, ClipPoseValue, I64, MAX_CLIP_BEHAVIORS,
    U64,
};
use ct_model::Clip;

pub(super) fn inspect(clip: &Clip) -> ClipBehaviors {
    let saved = &clip.transform.behaviors;
    ClipBehaviors {
        behavior_count: U64(saved.len() as u64),
        behaviors: saved
            .iter()
            .take(MAX_CLIP_BEHAVIORS)
            .enumerate()
            .map(|(index, behavior)| {
                let progress = &behavior.progress;
                ClipBehaviorInfo {
                    index: U64(index as u64),
                    kind: behavior.kind.into(),
                    phase: behavior.phase.into(),
                    amount: ClipPoseValue::from_saved(behavior.amount),
                    cycles: ClipPoseValue::from_saved(behavior.cycles),
                    progress: ClipBehaviorProgress {
                        value: ClipPoseValue::from_saved(progress.value),
                        key_count: U64(progress.keyframes.len() as u64),
                        first_key: progress.keyframes.first().map(|key| I64(key.time.ticks())),
                        last_key: progress.keyframes.last().map(|key| I64(key.time.ticks())),
                    },
                }
            })
            .collect(),
        behaviors_truncated: saved.len() > MAX_CLIP_BEHAVIORS,
    }
}

#[cfg(test)]
#[path = "clip_behaviors/tests.rs"]
mod tests;
