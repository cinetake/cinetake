//! One containing clip's saved corner curve, without source/quad validation.
use super::*;

fn project_page(
    channel: &ct_model::Animatable<[f32; 2]>,
    offset: u64,
    limit: u32,
) -> (
    [Option<ClipPoseValue>; 2],
    U64,
    Vec<ClipCornerKeyInfo>,
    Option<U64>,
) {
    let count = channel.keyframes.len() as u64;
    let slice = usize::try_from(offset)
        .ok()
        .and_then(|start| channel.keyframes.get(start..))
        .unwrap_or(&[]);
    let keys: Vec<_> = slice
        .iter()
        .take(limit as usize)
        .map(|key| ClipCornerKeyInfo {
            time: I64(key.time.ticks()),
            value: key.value.map(ClipPoseValue::from_saved),
            easing: key.easing.into(),
        })
        .collect();
    let next_offset = offset
        .checked_add(keys.len() as u64)
        .filter(|next| *next < count)
        .map(U64);
    (
        channel.value.map(ClipPoseValue::from_saved),
        U64(count),
        keys,
        next_offset,
    )
}
impl Session {
    pub(super) fn inspect_clip_corner_keys(
        &self,
        app: &EditorApp,
        clip: U64,
        corner_index: U64,
        offset: u64,
        limit: u32,
    ) -> Result<Outcome, Failure> {
        if clip.0 == 0 || corner_index.0 > 3 || !(1..=MAX_PAGE).contains(&limit) {
            return Err(Failure::new(
                Code::InvalidRequest,
                "corner keys require a positive clip, corner_index0..3 and limit1..64",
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
        let pin = saved.transform.corner_pin.as_ref().ok_or_else(|| {
            Failure::new(Code::NotFound, "containing clip has no saved corner pin")
        })?;
        let (base_value, key_count, keys, next_offset) =
            project_page(&pin.points[corner_index.0 as usize], offset, limit);
        Ok(Outcome::ClipCornerKeysInfo {
            inspection: ClipCornerKeysInspection {
                document: self.document_ref(app),
                clip,
                corner_index,
                key_count,
                base_value,
                keys,
                next_offset,
            },
        })
    }
}
#[cfg(test)]
#[path = "corner_keys_page/tests.rs"]
mod tests;
