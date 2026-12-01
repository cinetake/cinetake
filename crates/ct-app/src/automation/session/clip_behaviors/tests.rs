use super::*;
use crate::automation::protocol::*;
use ct_model::{
    ClipSource, Time,
    animation::{Easing, Keyframe},
    behavior::{Behavior, BehaviorKind, BehaviorPhase},
};
use serde_json::json;

#[test]
fn behavior_metadata_is_bounded_raw_required_nullable_and_older_omission_unknown() {
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([20, 40, 60, 255]),
        Time::ZERO,
        None,
    );
    let empty = inspect(&clip);
    assert_eq!(
        (
            empty.behavior_count,
            empty.behaviors.len(),
            empty.behaviors_truncated
        ),
        (U64(0), 0, false)
    );
    let mut behavior = Behavior::new(BehaviorKind::Shake, BehaviorPhase::Exit, clip.duration);
    behavior.amount = -0.0;
    behavior.cycles = -1.5;
    behavior.progress.value = -0.0;
    behavior.progress.keyframes = vec![
        Keyframe {
            time: Time(i64::MAX),
            value: f32::INFINITY,
            easing: Easing::Hold,
        },
        Keyframe {
            time: Time(i64::MIN),
            value: f32::NAN,
            easing: Easing::EaseOut,
        },
    ];
    clip.transform.behaviors = vec![behavior; 33];
    clip.transform.behaviors[1].amount = f32::NAN;
    clip.transform.behaviors[1].cycles = f32::INFINITY;
    clip.transform.behaviors[1].progress.value = f32::NEG_INFINITY;
    clip.transform.behaviors[1].progress.keyframes.clear();
    let before = format!("{clip:?}");
    let raw = inspect(&clip);
    assert_eq!(
        (
            raw.behavior_count,
            raw.behaviors.len(),
            raw.behaviors_truncated
        ),
        (U64(33), 32, true)
    );
    let first = &raw.behaviors[0];
    assert_eq!(
        (first.index, first.kind, first.phase),
        (U64(0), ClipBehaviorKind::Shake, ClipBehaviorPhase::Exit)
    );
    assert_eq!(first.amount.as_ref().unwrap().as_str(), "-0");
    assert_eq!(first.cycles.as_ref().unwrap().as_str(), "-1.5");
    assert_eq!(first.progress.value.as_ref().unwrap().as_str(), "-0");
    assert_eq!(
        (
            first.progress.key_count,
            first.progress.first_key,
            first.progress.last_key
        ),
        (U64(2), Some(I64(i64::MAX)), Some(I64(i64::MIN)))
    );
    let second = &raw.behaviors[1];
    assert!(second.amount.is_none() && second.cycles.is_none() && second.progress.value.is_none());
    assert_eq!(
        (
            second.progress.key_count,
            second.progress.first_key,
            second.progress.last_key
        ),
        (U64(0), None, None)
    );
    assert_eq!(raw.behaviors[31].index, U64(31));
    assert_eq!(
        format!("{clip:?}"),
        before,
        "observation never repairs legacy data"
    );
    let wire = serde_json::to_value(first).unwrap();
    assert_eq!(
        serde_json::from_value::<ClipBehaviorInfo>(wire.clone()).unwrap(),
        *first
    );
    for field in ["amount", "cycles", "progress"] {
        let mut bad = wire.clone();
        bad.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ClipBehaviorInfo>(bad).is_err());
    }
    for field in ["value", "first_key", "last_key"] {
        let mut bad = wire.clone();
        bad["progress"].as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ClipBehaviorInfo>(bad).is_err());
    }
    let old = json!({"id":"1","track":"2","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"1"});
    let row: ClipInfo = serde_json::from_value(old.clone()).unwrap();
    assert!(row.behaviors.is_none());
    assert_eq!(serde_json::to_value(row).unwrap(), old);
}
