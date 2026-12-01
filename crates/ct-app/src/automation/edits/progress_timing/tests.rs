use super::*;
use crate::automation::protocol::{MAX_PROGRESS_DURATION_TICKS, MIN_PROGRESS_DURATION_TICKS};
use ct_model::{Easing, Keyframe};

fn curve(times: &[i64]) -> Animatable<f32> {
    Animatable {
        value: -0.0,
        keyframes: times
            .iter()
            .enumerate()
            .map(|(index, time)| Keyframe {
                time: Time(*time),
                value: if index == 0 {
                    -0.0
                } else {
                    0.25 * index as f32
                },
                easing: if index % 2 == 0 {
                    Easing::Linear
                } else {
                    Easing::Hold
                },
            })
            .collect(),
    }
}
fn clocks(curve: &Animatable<f32>) -> Vec<i64> {
    curve.keyframes.iter().map(|key| key.time.ticks()).collect()
}
fn bits(curve: &Animatable<f32>) -> (u32, Vec<(i64, u32, Easing)>) {
    (
        curve.value.to_bits(),
        curve
            .keyframes
            .iter()
            .map(|key| (key.time.ticks(), key.value.to_bits(), key.easing))
            .collect(),
    )
}

#[test]
fn progress_affine_mapping_rounds_offsets_ties_up_preserves_bits_and_refuses_before_any_write() {
    let mut actual = curve(&[-10, -9, -8]);
    let original = actual.clone();
    assert!(retime(&mut actual, Time(-5), Time(MIN_PROGRESS_DURATION_TICKS + 1)).unwrap());
    assert_eq!(clocks(&actual), vec![-5, 352796, 705596]);
    let mut expected = original.clone();
    for (key, time) in expected.keyframes.iter_mut().zip([-5, 352796, 705596]) {
        key.time = Time(time);
    }
    assert_eq!(bits(&actual), bits(&expected));
    assert!(!retime(&mut actual, Time(-5), Time(MIN_PROGRESS_DURATION_TICKS + 1)).unwrap());
    let mut wide = curve(&[i64::MIN, 0, i64::MAX]);
    assert!(retime(&mut wide, Time::ZERO, Time(MAX_PROGRESS_DURATION_TICKS)).unwrap());
    assert_eq!(
        clocks(&wide),
        vec![
            0,
            MAX_PROGRESS_DURATION_TICKS / 2,
            MAX_PROGRESS_DURATION_TICKS
        ]
    );
    let mut negative = curve(&[-100, -50, 0]);
    retime(
        &mut negative,
        Time(-MAX_PROGRESS_DURATION_TICKS),
        Time(MAX_PROGRESS_DURATION_TICKS),
    )
    .unwrap();
    assert_eq!(
        clocks(&negative),
        vec![
            -MAX_PROGRESS_DURATION_TICKS,
            -MAX_PROGRESS_DURATION_TICKS / 2,
            0
        ]
    );
    for reason in 0..10 {
        let mut actual = curve(&[0, 1, 2_000_000]);
        let mut start = Time::ZERO;
        let mut duration = Time(MIN_PROGRESS_DURATION_TICKS);
        match reason {
            0 => {} // First interior offset rounds to zero and collapses a key.
            1 => actual.keyframes.clear(),
            2 => actual.keyframes.truncate(1),
            3 => actual = curve(&(0..65).collect::<Vec<_>>()),
            4 => actual.keyframes.reverse(),
            5 => actual.keyframes[1].time = Time::ZERO,
            6 => actual.value = f32::NAN,
            7 => actual.keyframes[1].value = f32::INFINITY,
            8 => start = Time(i64::MAX - 1),
            9 => duration = Time(MAX_PROGRESS_DURATION_TICKS + 1),
            _ => unreachable!(),
        }
        let before = bits(&actual);
        assert!(
            retime(&mut actual, start, duration).is_err(),
            "reason{reason}"
        );
        assert_eq!(bits(&actual), before);
    }
    for duration in [
        i64::MIN,
        -1,
        0,
        MIN_PROGRESS_DURATION_TICKS - 1,
        MAX_PROGRESS_DURATION_TICKS + 1,
        i64::MAX,
    ] {
        let mut actual = curve(&[0, 1]);
        let before = bits(&actual);
        assert!(retime(&mut actual, Time::ZERO, Time(duration)).is_err());
        assert_eq!(bits(&actual), before);
    }
    let mut actual = curve(&(0..64).collect::<Vec<_>>());
    assert!(retime(&mut actual, Time(17), Time(MIN_PROGRESS_DURATION_TICKS)).unwrap());
    assert_eq!(
        (clocks(&actual)[0], *clocks(&actual).last().unwrap()),
        (17, 17 + MIN_PROGRESS_DURATION_TICKS)
    );
    assert!(clocks(&actual).windows(2).all(|pair| pair[0] < pair[1]));
    // The actual row/path helpers share the mapper but retain their own target
    // semantics, including an existing behavior index above the append cap.
    use ct_model::{
        ClipSource,
        behavior::{Behavior, BehaviorKind, BehaviorPhase},
        motion::MotionPath,
    };
    let mut timeline = Timeline::with_tracks(2);
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([20, 40, 60, 255]),
        Time::ZERO,
        None,
    );
    let mut row = Behavior::new(BehaviorKind::Fade, BehaviorPhase::Entry, clip.duration);
    row.progress = curve(&[-10, -9, -8]);
    clip.transform.behaviors = vec![row; 36];
    let mut path = MotionPath::new(vec![[1.0, 2.0], [3.0, 4.0]], clip.duration);
    path.progress = curve(&[-10, -9, -8]);
    clip.transform.motion_path = Some(path);
    let id = timeline.insert_clip(0, clip).unwrap();
    let original = timeline.clone();
    assert!(
        super::super::behavior_timing::set(
            &mut timeline,
            id,
            35,
            Time::ZERO,
            Time(MIN_PROGRESS_DURATION_TICKS + 1)
        )
        .unwrap()
    );
    assert_eq!(
        clocks(&timeline.tracks[0].clips[0].transform.behaviors[35].progress),
        vec![0, 352801, 705601]
    );
    assert_eq!(
        bits(&timeline.tracks[0].clips[0].transform.behaviors[0].progress),
        bits(&original.tracks[0].clips[0].transform.behaviors[0].progress)
    );
    assert!(
        super::super::path_duration::set(&mut timeline, id, Time(MIN_PROGRESS_DURATION_TICKS + 1))
            .unwrap()
    );
    assert_eq!(
        clocks(
            &timeline.tracks[0].clips[0]
                .transform
                .motion_path
                .as_ref()
                .unwrap()
                .progress
        ),
        vec![-10, 352791, 705591]
    );
    assert_eq!(
        super::super::behavior_timing::set(
            &mut timeline,
            id,
            36,
            Time::ZERO,
            Time(MIN_PROGRESS_DURATION_TICKS)
        ),
        Err(EditError::NotFound)
    );
    for reason in 0..4 {
        let mut actual = original.clone();
        match reason {
            0 => actual.tracks[0].locked = true,
            1 => {
                let copy = actual.tracks[0].clips[0].clone();
                actual.tracks[1].clips.push(copy);
            }
            2 => actual.tracks[0].clips[0].duration = Time::ZERO,
            3 => {
                actual.tracks[0].clips[0].source = ClipSource::Media {
                    media: ct_model::MediaId(7),
                    video_stream: None,
                    audio_stream: Some(0),
                }
            }
            _ => unreachable!(),
        }
        let before = actual.clone();
        assert!(
            super::super::behavior_timing::set(
                &mut actual,
                id,
                0,
                Time::ZERO,
                Time(MIN_PROGRESS_DURATION_TICKS)
            )
            .is_err()
        );
        assert!(
            super::super::path_duration::set(&mut actual, id, Time(MIN_PROGRESS_DURATION_TICKS))
                .is_err()
        );
        assert_eq!(actual, before);
    }
}
