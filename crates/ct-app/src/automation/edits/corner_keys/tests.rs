use super::*;
use ct_model::{Clip, ClipSource, motion::CornerPin, timed_layout};

fn fixture() -> (Timeline, ClipId) {
    let mut timeline = Timeline::with_tracks(2);
    let mut clip = Clip::new(
        Time(17),
        Time::from_millis(2000),
        ClipSource::Color([20, 40, 60, 255]),
        Time(7),
        None,
    );
    let mut pin = CornerPin::default();
    pin.points[0].value = [-0.0, 5.25];
    pin.points[0].set_at(Time::ZERO, [-0.0, 0.0], true);
    pin.points[0].keyframes[0].easing = Easing::Linear;
    pin.points[0].set_at(clip.duration, [1.0, -2.0], true);
    pin.points[0].keyframes[1].easing = Easing::Hold;
    pin.points[2].set_at(Time(37), [2.75, -1.5], true);
    clip.transform.corner_pin = Some(pin);
    clip.transform.position.set_at(Time(13), [17.0, 23.0], true);
    clip.transform.crop.set_at(Time(19), [0.125; 4], true);
    clip.audio.volume.set_at(Time(31), 0.25, true);
    let id = timeline.insert_clip(0, clip).unwrap();
    (timeline, id)
}
fn recipe(clip: &Clip) -> timed_layout::Recipe {
    let channels = timed_layout::Channels::capture(clip);
    timed_layout::Recipe {
        role: timed_layout::Role::Screen,
        local_start: Time::ZERO,
        sequence: timed_layout::Sequence {
            duration: clip.duration,
            options: timed_layout::Options::default(),
            segments: vec![timed_layout::Segment {
                start: Time::ZERO,
                preset: timed_layout::Preset::ScreenOnly,
                transition: Time::ZERO,
                easing: Easing::Linear,
            }],
        },
        baseline: channels.clone(),
        expected: channels,
        guard: timed_layout::Guard {
            source: timed_layout::Source {
                media: ct_model::MediaId(7),
                video_stream: Some(0),
                audio_stream: None,
            },
            source_in: clip.source_in,
            source_len: clip.source_len,
            duration: clip.duration,
            speed: clip.speed,
            canvas: [640, 360],
            natural_size: [640, 360],
            rotation: clip.transform.rotation.clone(),
        },
    }
}

#[test]
fn corner_keys_preserve_whole_other_slot_model_easing_promotion_bits_and_guard_chosen_curve() {
    let (original, id) = fixture();
    let mut actual = original.clone();
    assert!(!upsert(&mut actual, id, 0, Time::ZERO, 0, 0).unwrap());
    assert!(!remove(&mut actual, id, 0, Time(1)).unwrap());
    assert!(same(&original, &actual));
    assert_eq!(
        actual.tracks[0].clips[0]
            .transform
            .corner_pin
            .as_ref()
            .unwrap()
            .points[0]
            .keyframes[0]
            .value[0]
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    for (wire, model, fraction) in [
        (TransitionEasing::Linear, Easing::Linear, 0.25),
        (TransitionEasing::EaseIn, Easing::EaseIn, 0.015625),
        (TransitionEasing::EaseOut, Easing::EaseOut, 0.578125),
        (TransitionEasing::EaseInOut, Easing::EaseInOut, 0.0625),
        (TransitionEasing::Hold, Easing::Hold, 0.0),
    ] {
        let mut actual = original.clone();
        assert_eq!(
            set_easing(&mut actual, id, 0, Time::ZERO, wire).unwrap(),
            model != Easing::Linear
        );
        let mut expected = original.clone();
        expected.tracks[0].clips[0]
            .transform
            .corner_pin
            .as_mut()
            .unwrap()
            .points[0]
            .keyframes[0]
            .easing = model;
        assert_eq!(actual, expected);
        assert_eq!(
            actual.tracks[0].clips[0]
                .transform
                .corner_pin
                .as_ref()
                .unwrap()
                .points[0]
                .at(Time::from_millis(500)),
            [fraction, -2.0 * fraction]
        );
    }
    assert!(upsert(&mut actual, id, 0, Time::ZERO, 250000, 125000).unwrap());
    assert!(upsert(&mut actual, id, 0, Time::from_millis(1000), 500000, 250000).unwrap());
    let keys = &actual.tracks[0].clips[0]
        .transform
        .corner_pin
        .as_ref()
        .unwrap()
        .points[0];
    assert_eq!(
        keys.keyframes.iter().map(|k| k.easing).collect::<Vec<_>>(),
        vec![Easing::Linear, Easing::EaseInOut, Easing::Hold]
    );
    assert_eq!(keys.at(Time::from_millis(500)), [0.375, 0.1875]);
    for time in [Time::from_millis(1000), Time::ZERO, Time::from_millis(2000)] {
        assert!(remove(&mut actual, id, 0, time).unwrap());
    }
    let mut expected = original.clone();
    expected.tracks[0].clips[0]
        .transform
        .corner_pin
        .as_mut()
        .unwrap()
        .points[0] = Animatable::constant([1.0, -2.0]);
    assert_eq!(
        actual, expected,
        "only chosen point changes; final key removal never removes pin"
    );
    assert_eq!(
        set_easing(&mut actual, id, 0, Time::ZERO, TransitionEasing::Hold),
        Err(EditError::NotFound)
    );
    for reason in 0..12 {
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
            4 => actual.tracks[0].clips[0].transform.corner_pin = None,
            5 => {
                actual.tracks[0].clips[0]
                    .transform
                    .corner_pin
                    .as_mut()
                    .unwrap()
                    .points[0]
                    .value[1] = f32::NAN
            }
            6 => {
                actual.tracks[0].clips[0]
                    .transform
                    .corner_pin
                    .as_mut()
                    .unwrap()
                    .points[0]
                    .keyframes[1]
                    .value[1] = f32::INFINITY
            }
            7 => actual.tracks[0].clips[0]
                .transform
                .corner_pin
                .as_mut()
                .unwrap()
                .points[0]
                .keyframes
                .reverse(),
            8 => {
                actual.tracks[0].clips[0]
                    .transform
                    .corner_pin
                    .as_mut()
                    .unwrap()
                    .points[0]
                    .keyframes[1]
                    .time = Time::ZERO
            }
            9 => {
                actual.tracks[0].clips[0]
                    .transform
                    .corner_pin
                    .as_mut()
                    .unwrap()
                    .points[0]
                    .keyframes[0]
                    .time = Time(-1)
            }
            10 => {
                let clip = &mut actual.tracks[0].clips[0];
                clip.timed_layout = Some(recipe(clip));
            }
            11 => {
                actual.tracks[0].clips[0]
                    .transform
                    .corner_pin
                    .as_mut()
                    .unwrap()
                    .points[0]
                    .keyframes[1]
                    .time = Time::from_millis(2000) + Time(1)
            }
            _ => unreachable!(),
        }
        let before = actual.clone();
        let debug = format!("{actual:?}");
        assert!(
            upsert(&mut actual, id, 0, Time::ZERO, 0, 0).is_err(),
            "reason{reason}"
        );
        assert!(
            remove(&mut actual, id, 0, Time(1)).is_err(),
            "reason{reason}"
        );
        assert!(
            set_easing(&mut actual, id, 0, Time::ZERO, TransitionEasing::Linear).is_err(),
            "reason{reason}"
        );
        assert!(same(&before, &actual));
        assert_eq!(format!("{actual:?}"), debug);
    }
    let mut actual = original.clone();
    for (corner, time) in [
        (4, Time::ZERO),
        (u64::MAX, Time::ZERO),
        (0, Time(-1)),
        (0, Time::from_millis(2000) + Time(1)),
    ] {
        assert!(upsert(&mut actual, id, corner, time, 0, 0).is_err());
        assert!(remove(&mut actual, id, corner, time).is_err());
    }
    for coordinate in [-2000001, 3000001, i64::MIN, i64::MAX] {
        assert!(upsert(&mut actual, id, 0, Time::ZERO, coordinate, 0).is_err());
    }
    assert!(upsert(&mut actual, ClipId(0), 0, Time::ZERO, 0, 0).is_err());
    assert!(remove(&mut actual, ClipId(u64::MAX), 0, Time::ZERO).is_err());
    assert_eq!(actual, original);
    for corner in 0..4 {
        let mut actual = original.clone();
        let mut expected = original.clone();
        assert!(upsert(&mut actual, id, corner, Time::ZERO, -2000000, 3000000).unwrap());
        expected.tracks[0].clips[0]
            .transform
            .corner_pin
            .as_mut()
            .unwrap()
            .points[corner as usize]
            .set_at(Time::ZERO, [-2.0, 3.0], true);
        assert_eq!(actual, expected, "only indexed point{corner} changes");
    }
    let point = &mut actual.tracks[0].clips[0]
        .transform
        .corner_pin
        .as_mut()
        .unwrap()
        .points[0];
    point.keyframes.clear();
    for tick in 0..65 {
        point.set_at(Time(tick), [0.0, 0.0], true);
    }
    assert!(upsert(&mut actual, id, 0, Time(65), 0, 0).is_err());
    assert!(upsert(&mut actual, id, 0, Time(64), -2000000, 3000000).unwrap());
    assert!(set_easing(&mut actual, id, 0, Time(64), TransitionEasing::Linear).unwrap());
    assert!(remove(&mut actual, id, 0, Time(64)).unwrap());
    assert!(upsert(&mut actual, id, 0, Time(64), 0, 0).is_err());
    assert!(remove(&mut actual, id, 0, Time(63)).unwrap());
    assert!(upsert(&mut actual, id, 0, Time(64), 0, 0).unwrap());
    let mut actual = original.clone();
    actual.tracks[0].clips[0]
        .transform
        .corner_pin
        .as_mut()
        .unwrap()
        .points[3]
        .value[0] = f32::NAN;
    let before = actual.clone();
    assert!(!upsert(&mut actual, id, 0, Time::ZERO, 0, 0).unwrap());
    assert!(
        same(&before, &actual),
        "other point does not veto chosen curve"
    );
    let mut bits = original.clone();
    bits.tracks[0].clips[0]
        .transform
        .corner_pin
        .as_mut()
        .unwrap()
        .points[0]
        .value[0] = 0.0;
    assert!(
        !same(&original, &bits),
        "complete slot comparison includes dormant base bits"
    );
}
