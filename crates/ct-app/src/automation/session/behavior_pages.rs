//! Raw saved containing-clip behavior rows; no source or progress-curve traversal.
use super::*;

fn row(index: u64, behavior: &ct_model::behavior::Behavior) -> ClipBehaviorInfo {
    let progress = &behavior.progress;
    ClipBehaviorInfo {
        index: U64(index),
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
}

impl Session {
    pub(super) fn inspect_clip_behaviors(
        &self,
        app: &EditorApp,
        clip: U64,
        offset: u64,
        limit: u32,
    ) -> Result<Outcome, Failure> {
        if clip.0 == 0 || !(1..=MAX_PAGE).contains(&limit) {
            return Err(Failure::new(
                Code::InvalidRequest,
                "behavior inspection requires a positive saved clip ID and limit 1..64",
            ));
        }
        let mut matching = app
            .project()
            .timeline
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .filter(|item| item.id.0 == clip.0);
        let saved = matching
            .next()
            .ok_or_else(|| Failure::new(Code::NotFound, "clip is absent from the current focus"))?;
        if matching.next().is_some() {
            return Err(Failure::new(
                Code::InvalidEdit,
                "focused clip identity is ambiguous",
            ));
        }
        let behaviors = &saved.transform.behaviors;
        let total_count = behaviors.len() as u64;
        let slice = usize::try_from(offset)
            .ok()
            .and_then(|start| behaviors.get(start..))
            .unwrap_or(&[]);
        let rows: Vec<_> = slice
            .iter()
            .take(limit as usize)
            .enumerate()
            // An existing slice row proves offset+index is within saved length.
            .map(|(index, behavior)| row(offset + index as u64, behavior))
            .collect();
        let next_offset = offset
            .checked_add(rows.len() as u64)
            .filter(|next| *next < total_count)
            .map(U64);
        Ok(Outcome::ClipBehaviorsInfo {
            inspection: ClipBehaviorsInspection {
                document: self.document_ref(app),
                clip,
                total_count: U64(total_count),
                rows,
                next_offset,
            },
        })
    }
}

#[cfg(test)]
#[path = "behavior_pages/tests.rs"]
mod tests;
