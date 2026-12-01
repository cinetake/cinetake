//! Borrow one saved scalar progress channel and project only the requested rows.
use super::*;

impl Session {
    pub(super) fn inspect_clip_progress_keys(
        &self,
        app: &EditorApp,
        clip: U64,
        target: ClipProgressTarget,
        offset: u64,
        limit: u32,
    ) -> Result<Outcome, Failure> {
        if clip.0 == 0 || !(1..=MAX_PAGE).contains(&limit) {
            return Err(Failure::new(
                Code::InvalidRequest,
                "progress keys require a positive saved clip ID and limit1..64",
            ));
        }
        let mut matching = app
            .project()
            .timeline
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .filter(|saved| saved.id.0 == clip.0);
        let saved = matching
            .next()
            .ok_or_else(|| Failure::new(Code::NotFound, "clip is absent from the current focus"))?;
        if matching.next().is_some() {
            return Err(Failure::new(
                Code::InvalidEdit,
                "focused clip identity is ambiguous",
            ));
        }
        let channel = match target {
            ClipProgressTarget::Behavior { index } => usize::try_from(index.0)
                .ok()
                .and_then(|index| saved.transform.behaviors.get(index))
                .map(|behavior| &behavior.progress)
                .ok_or_else(|| Failure::new(Code::NotFound, "saved behavior row is absent"))?,
            ClipProgressTarget::MotionPath {} => saved
                .transform
                .motion_path
                .as_ref()
                .map(|path| &path.progress)
                .ok_or_else(|| Failure::new(Code::NotFound, "saved motion path is absent"))?,
        };
        let total_count = channel.keyframes.len() as u64;
        let slice = usize::try_from(offset)
            .ok()
            .and_then(|start| channel.keyframes.get(start..))
            .unwrap_or(&[]);
        let keys: Vec<_> = slice
            .iter()
            .take(limit as usize)
            .enumerate()
            .map(|(index, key)| {
                Ok(ClipProgressKeyInfo {
                    index: U64(offset.checked_add(index as u64).ok_or_else(|| {
                        Failure::new(
                            Code::ResourceLimit,
                            "progress key index cannot be represented",
                        )
                    })?),
                    time: I64(key.time.ticks()),
                    value: ClipPoseValue::from_saved(key.value),
                    easing: key.easing.into(),
                })
            })
            .collect::<Result<_, Failure>>()?;
        let next_offset = offset
            .checked_add(keys.len() as u64)
            .filter(|next| *next < total_count)
            .map(U64);
        Ok(Outcome::ClipProgressKeysInfo {
            inspection: ClipProgressKeysInspection {
                document: self.document_ref(app),
                clip,
                target,
                total_count: U64(total_count),
                base_value: ClipPoseValue::from_saved(channel.value),
                keys,
                next_offset,
            },
        })
    }
}

#[cfg(test)]
#[path = "progress_keys/tests.rs"]
mod tests;
