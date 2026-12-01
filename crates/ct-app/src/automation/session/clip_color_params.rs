//! At most four borrowed declaration/value slots; no package/source validation.
use super::{
    ClipColorEffectInfo, ClipColorParameterInfo, ClipEffectRange, ClipEffectText, ClipEffectValue,
    ClipPoseValue, U64,
};
use ct_model::Clip;

fn prefix(text: &str, limit: usize) -> ClipEffectText {
    let mut end = text.len().min(limit);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    ClipEffectText {
        text: text[..end].to_owned(),
        truncated: end != text.len(),
    }
}

pub(super) fn inspect(clip: &Clip) -> ClipColorEffectInfo {
    let Some(effect) = &clip.effects.custom_color else {
        return ClipColorEffectInfo::None {};
    };
    let items = effect
        .package
        .parameters
        .iter()
        .take(4)
        .enumerate()
        .map(|(index, parameter)| {
            let range = match (
                ClipPoseValue::from_saved(parameter.min),
                ClipPoseValue::from_saved(parameter.default),
                ClipPoseValue::from_saved(parameter.max),
            ) {
                (Some(min), Some(default), Some(max)) => {
                    ClipEffectRange::Finite { min, default, max }
                }
                _ => ClipEffectRange::Invalid {},
            };
            let value = match effect.values.get(index) {
                None => ClipEffectValue::Missing {},
                Some(value) => match ClipPoseValue::from_saved(*value) {
                    Some(value) => ClipEffectValue::Finite { value },
                    None => ClipEffectValue::Invalid {},
                },
            };
            ClipColorParameterInfo {
                index: U64(index as u64),
                id: prefix(&parameter.id, 32),
                label: prefix(&parameter.label, 128),
                range,
                value,
            }
        })
        .collect();
    ClipColorEffectInfo::Parameters {
        enabled: effect.enabled,
        declared_count: U64(effect.package.parameters.len() as u64),
        value_count: U64(effect.values.len() as u64),
        items,
        items_truncated: effect.package.parameters.len() > 4,
    }
}

#[cfg(test)]
#[path = "clip_color_params/tests.rs"]
mod tests;
