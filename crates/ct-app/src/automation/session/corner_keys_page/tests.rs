use super::*;
use ct_model::{Animatable, Easing, Keyframe, Time};
use serde_json::json;
#[test]
fn corner_projection_preserves_raw_pairs_order_duplicates_nonfinite_bits_and_complete_paging() {
    let channel = Animatable {
        value: [-0.0, f32::NAN],
        keyframes: (0..137)
            .map(|index| Keyframe {
                time: Time(match index {
                    0 => i64::MAX,
                    1 | 2 => -9,
                    _ => index * 11,
                }),
                value: match index {
                    0 => [f32::INFINITY, -7.25],
                    1 => [-0.0, f32::NEG_INFINITY],
                    _ => [index as f32, -(index as f32)],
                },
                easing: [
                    Easing::Linear,
                    Easing::EaseIn,
                    Easing::EaseOut,
                    Easing::EaseInOut,
                    Easing::Hold,
                ][index as usize % 5],
            })
            .collect(),
    };
    let before: Vec<_> = channel
        .keyframes
        .iter()
        .map(|key| (key.time, key.value.map(f32::to_bits), key.easing))
        .collect();
    let mut all = Vec::new();
    for (offset, count, next) in [
        (0, 64, Some(U64(64))),
        (64, 64, Some(U64(128))),
        (128, 9, None),
    ] {
        let (base, total, keys, next_offset) = project_page(&channel, offset, 64);
        assert_eq!(serde_json::to_value(base).unwrap(), json!(["-0", null]));
        assert_eq!(total, U64(137));
        assert_eq!(keys.len(), count);
        assert_eq!(next_offset, next);
        all.extend(keys);
    }
    assert_eq!(all.len(), 137);
    assert_eq!(all[0].time, I64(i64::MAX));
    assert_eq!(all[1].time, I64(-9));
    assert_eq!(all[2].time, I64(-9));
    assert_eq!(
        serde_json::to_value(&all[0].value).unwrap(),
        json!([null, "-7.25"])
    );
    assert_eq!(
        serde_json::to_value(&all[1].value).unwrap(),
        json!(["-0", null])
    );
    assert_eq!(all[4].easing, TransitionEasing::Hold);
    assert_eq!(all[136].time, I64(1496));
    assert_eq!(
        serde_json::to_value(&all[136].value).unwrap(),
        json!(["136", "-136"])
    );
    for offset in [137, u64::MAX] {
        let (_, total, keys, next) = project_page(&channel, offset, 64);
        assert_eq!(total, U64(137));
        assert!(keys.is_empty());
        assert!(next.is_none());
    }
    assert_eq!(channel.value[0].to_bits(), (-0.0_f32).to_bits());
    assert!(channel.value[1].is_nan());
    assert_eq!(
        channel
            .keyframes
            .iter()
            .map(|key| (key.time, key.value.map(f32::to_bits), key.easing))
            .collect::<Vec<_>>(),
        before
    );
}
