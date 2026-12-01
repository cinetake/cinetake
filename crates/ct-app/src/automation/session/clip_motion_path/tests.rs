use super::*;
use crate::automation::protocol::*;
use ct_model::{Animatable, Clip, ClipSource, Easing, Keyframe, Time, motion::MotionPath};
use serde_json::json;
#[test]
fn motion_path_raw_bounded_stored_order_independent_null_axes_required_progress_and_old_omission() {
    let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"1"});
    let row: ClipInfo = serde_json::from_value(old.clone()).unwrap();
    assert!(row.motion_path.is_none());
    assert_eq!(serde_json::to_value(row).unwrap(), old);
    let mut clip = Clip::new(
        Time::ZERO,
        Time(1),
        ClipSource::Color([0; 4]),
        Time::ZERO,
        None,
    );
    assert_eq!(inspect(&clip), ClipMotionPathInfo::None {});
    clip.transform.motion_path = Some(MotionPath {
        points: vec![[f32::NAN, -0.0]; 65],
        progress: Animatable {
            value: f32::INFINITY,
            keyframes: (0..65)
                .map(|index| Keyframe {
                    time: Time(-index),
                    value: if index == 0 { f32::NEG_INFINITY } else { -5.25 },
                    easing: Easing::Hold,
                })
                .collect(),
        },
    });
    let ClipMotionPathInfo::Saved {
        point_count,
        points,
        points_truncated,
        progress,
    } = inspect(&clip)
    else {
        panic!("raw path")
    };
    assert_eq!(point_count, U64(65));
    assert_eq!(points.len(), 64);
    assert!(points_truncated);
    assert!(points[0][0].is_none());
    assert_eq!(points[0][1].as_ref().unwrap().as_str(), "-0");
    assert!(progress.value.is_none());
    assert_eq!(progress.key_count, U64(65));
    assert_eq!(progress.keys.len(), 64);
    assert!(progress.keys_truncated);
    assert!(progress.keys[0].value.is_none());
    assert_eq!(progress.keys[1].time, I64(-1));
    assert_eq!(progress.keys[1].value.as_ref().unwrap().as_str(), "-5.25");
    let raw = serde_json::to_value(inspect(&clip)).unwrap();
    assert_eq!(
        serde_json::from_value::<ClipMotionPathInfo>(raw.clone()).unwrap(),
        inspect(&clip)
    );
    for missing in ["value", "key_count", "keys", "keys_truncated"] {
        let mut bad = raw.clone();
        bad["progress"].as_object_mut().unwrap().remove(missing);
        assert!(serde_json::from_value::<ClipMotionPathInfo>(bad).is_err());
    }
    let mut bad = raw.clone();
    bad["progress"]["keys"][0]
        .as_object_mut()
        .unwrap()
        .remove("value");
    assert!(serde_json::from_value::<ClipMotionPathInfo>(bad).is_err());
    for point in [
        json!([null]),
        json!([null, null, null]),
        json!(["NaN", "0"]),
        json!([0, "0"]),
        json!(["1.0", "0"]),
    ] {
        let mut bad = raw.clone();
        bad["points"][0] = point;
        assert!(serde_json::from_value::<ClipMotionPathInfo>(bad).is_err());
    }
    assert_eq!(
        clip.transform.motion_path.as_ref().unwrap().points.len(),
        65
    );
    assert_eq!(
        clip.transform
            .motion_path
            .as_ref()
            .unwrap()
            .progress
            .keyframes
            .len(),
        65
    );
}
