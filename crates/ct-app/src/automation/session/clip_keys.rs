//! One raw saved animation channel of a unique current-focus containing clip.
use super::*;

fn scalar(value: f32) -> ClipKeyValue {
    ClipKeyValue::Scalar {
        value: ClipPoseValue::from_saved(value),
    }
}

fn position(value: [f32; 2]) -> ClipKeyValue {
    ClipKeyValue::Position {
        value: value.map(ClipPoseValue::from_saved),
    }
}

fn crop([left, top, right, bottom]: [f32; 4]) -> ClipKeyValue {
    ClipKeyValue::Crop {
        left: ClipPoseValue::from_saved(left),
        top: ClipPoseValue::from_saved(top),
        right: ClipPoseValue::from_saved(right),
        bottom: ClipPoseValue::from_saved(bottom),
    }
}

fn project_page<T: Copy>(
    channel: &ct_model::Animatable<T>,
    offset: u64,
    limit: u32,
    value: impl Fn(T) -> ClipKeyValue,
) -> (ClipKeyValue, U64, Vec<ClipKeyInfo>, Option<U64>) {
    let count = channel.keyframes.len() as u64;
    let slice = usize::try_from(offset)
        .ok()
        .and_then(|start| channel.keyframes.get(start..))
        .unwrap_or(&[]);
    let keys: Vec<_> = slice
        .iter()
        .take(limit as usize)
        .map(|key| ClipKeyInfo {
            time: I64(key.time.ticks()),
            value: value(key.value),
            easing: key.easing.into(),
        })
        .collect();
    let next_offset = offset
        .checked_add(keys.len() as u64)
        .filter(|next| *next < count)
        .map(U64);
    (value(channel.value), U64(count), keys, next_offset)
}

impl Session {
    pub(super) fn inspect_clip_keys(
        &self,
        app: &EditorApp,
        clip: U64,
        animation_channel: AnimationChannel,
        offset: u64,
        limit: u32,
    ) -> Result<Outcome, Failure> {
        if clip.0 == 0 || !(1..=MAX_PAGE).contains(&limit) {
            return Err(Failure::new(
                Code::InvalidRequest,
                "key inspection requires a positive saved clip ID and limit 1..64",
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
        let (base_value, key_count, keys, next_offset) = match animation_channel {
            AnimationChannel::Position => {
                project_page(&saved.transform.position, offset, limit, position)
            }
            AnimationChannel::Scale => project_page(&saved.transform.scale, offset, limit, scalar),
            AnimationChannel::Rotation => {
                project_page(&saved.transform.rotation, offset, limit, scalar)
            }
            AnimationChannel::Opacity => {
                project_page(&saved.transform.opacity, offset, limit, scalar)
            }
            AnimationChannel::Crop => project_page(&saved.transform.crop, offset, limit, crop),
            AnimationChannel::AudioGain => project_page(&saved.audio.volume, offset, limit, scalar),
        };
        Ok(Outcome::ClipKeysInfo {
            inspection: ClipKeysInspection {
                document: self.document_ref(app),
                clip,
                animation_channel,
                key_count,
                base_value,
                keys,
                next_offset,
            },
        })
    }
}

#[cfg(test)]
#[path = "clip_keys/tests.rs"]
mod tests;
