use super::*;
use ct_model::{Clip, ClipSource, MediaId};

fn fixture() -> (Timeline, ClipId) {
    let mut timeline = Timeline::with_tracks(2);
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([20, 40, 60, 255]),
        Time(7),
        None,
    );
    clip.transform.scale.value = -0.0;
    clip.transform.scale.set_at(Time::ZERO, -0.0, true);
    clip.transform.scale.keyframes[0].easing = Easing::Linear;
    clip.transform
        .scale
        .set_at(Time::from_millis(2000), 1.0, true);
    clip.transform.scale.keyframes[1].easing = Easing::Hold;
    clip.transform
        .position
        .set_at(Time(11), [17.0, -23.0], true);
    clip.transform.rotation.set_at(Time(19), 12.5, true);
    clip.transform.opacity.set_at(Time(23), 0.75, true);
    clip.audio.volume.set_at(Time(31), 0.25, true);
    let id = timeline.insert_clip(0, clip).unwrap();
    (timeline, id)
}

#[test]
fn scale_keys_change_only_scale_with_exact_model_semantics_and_guarded_refusals() {
    let (original, id) = fixture();
    for (wire, model, sample) in [
        (TransitionEasing::Linear, Easing::Linear, 0.25),
        (TransitionEasing::EaseIn, Easing::EaseIn, 0.015625),
        (TransitionEasing::EaseOut, Easing::EaseOut, 0.578125),
        (TransitionEasing::EaseInOut, Easing::EaseInOut, 0.0625),
        (TransitionEasing::Hold, Easing::Hold, 0.0),
    ] {
        let mut actual = original.clone();
        assert_eq!(
            set_easing(&mut actual, id, Time::ZERO, wire).unwrap(),
            model != Easing::Linear
        );
        let mut expected = original.clone();
        expected.tracks[0].clips[0].transform.scale.keyframes[0].easing = model;
        assert_eq!(actual, expected);
        assert_eq!(
            actual.tracks[0].clips[0].transform.scale.keyframes[0]
                .value
                .to_bits(),
            (-0.0_f32).to_bits()
        );
        assert_eq!(
            actual.tracks[0].clips[0]
                .transform
                .scale
                .at(Time::from_millis(500)),
            sample
        );
        assert!(!set_easing(&mut actual, id, Time::ZERO, wire).unwrap());
        assert!(!remove(&mut actual, id, Time(1)).unwrap());
        assert!(same(&actual, &expected));
    }
    let mut actual = original.clone();
    assert!(upsert(&mut actual, id, Time::ZERO, 250000).unwrap());
    assert!(upsert(&mut actual, id, Time::from_millis(1000), 500000).unwrap());
    let mut expected = original.clone();
    expected.tracks[0].clips[0]
        .transform
        .scale
        .set_at(Time::ZERO, 0.25, true);
    expected.tracks[0].clips[0]
        .transform
        .scale
        .set_at(Time::from_millis(1000), 0.5, true);
    assert_eq!(actual, expected);
    assert_eq!(
        actual.tracks[0].clips[0].transform.scale.keyframes[1].easing,
        Easing::EaseInOut
    );
    assert!(!upsert(&mut actual, id, Time::ZERO, 250000).unwrap());
    assert!(remove(&mut actual, id, Time::from_millis(1000)).unwrap());
    assert!(remove(&mut actual, id, Time::ZERO).unwrap());
    assert!(remove(&mut actual, id, Time::from_millis(2000)).unwrap());
    expected.tracks[0].clips[0].transform.scale = Animatable::constant(1.0);
    assert_eq!(actual, expected);
    for reason in 0..12 {
        let mut actual = original.clone();
        match reason {
            0 => actual.tracks[0].locked = true,
            1 => {
                let duplicate = actual.tracks[0].clips[0].clone();
                actual.tracks[1].clips.push(duplicate);
            }
            2 => {
                actual.tracks[0].clips[0].source = ClipSource::Media {
                    media: MediaId(1),
                    video_stream: None,
                    audio_stream: Some(0),
                }
            }
            3 => actual.tracks[0].clips[0].transform.scale.keyframes[1].time = Time::ZERO,
            4 => actual.tracks[0].clips[0]
                .transform
                .scale
                .keyframes
                .reverse(),
            5 => actual.tracks[0].clips[0].transform.scale.keyframes[0].time = Time(-1),
            6 => {
                actual.tracks[0].clips[0].transform.scale.keyframes[1].time =
                    Time::from_millis(2000) + Time(1)
            }
            7 => actual.tracks[0].clips[0].transform.scale.keyframes[1].value = f32::NAN,
            8 => actual.tracks[0].clips[0].transform.scale.value = f32::INFINITY,
            9 => actual.tracks[0].clips[0].duration = Time::ZERO,
            10 => actual.tracks[0].clips[0].duration = Time(-1),
            11 => {
                use ct_model::timed_layout::{
                    Channels, Guard, Options, Preset, Recipe, Role, Segment, Sequence,
                };
                let clip = &mut actual.tracks[0].clips[0];
                clip.source = ClipSource::Media {
                    media: MediaId(1),
                    video_stream: Some(0),
                    audio_stream: None,
                };
                clip.timed_layout = Some(Recipe {
                    role: Role::Screen,
                    sequence: Sequence {
                        duration: clip.duration,
                        segments: vec![Segment {
                            start: Time::ZERO,
                            preset: Preset::ScreenOnly,
                            transition: Time::ZERO,
                            easing: Easing::Hold,
                        }],
                        options: Options::default(),
                    },
                    local_start: Time::ZERO,
                    baseline: Channels::capture(clip),
                    expected: Channels::capture(clip),
                    guard: Guard::capture(clip, [1920, 1080], [1280, 720]).unwrap(),
                });
            }
            _ => unreachable!(),
        }
        let before = serde_json::to_vec(&actual).unwrap();
        assert!(upsert(&mut actual, id, Time::from_millis(2000), 1000000).is_err());
        assert!(remove(&mut actual, id, Time(1)).is_err());
        assert!(set_easing(&mut actual, id, Time::ZERO, TransitionEasing::Linear).is_err());
        assert_eq!(serde_json::to_vec(&actual).unwrap(), before);
    }
    let mut actual = original.clone();
    for time in [Time(-1), Time::from_millis(2000) + Time(1)] {
        assert!(upsert(&mut actual, id, time, 10000).is_err());
        assert!(remove(&mut actual, id, time).is_err());
    }
    for ppm in [0, 9999, 20000001, u64::MAX] {
        assert!(upsert(&mut actual, id, Time::ZERO, ppm).is_err());
    }
    assert!(set_easing(&mut actual, id, Time(1), TransitionEasing::Hold).is_err());
    assert!(remove(&mut actual, ClipId(0), Time::ZERO).is_err());
    assert_eq!(actual, original);
    let channel = &mut actual.tracks[0].clips[0].transform.scale;
    channel.keyframes.clear();
    for index in 0..65 {
        channel.set_at(Time(index), -31.5, true);
    }
    assert!(upsert(&mut actual, id, Time(65), 10000).is_err());
    assert!(upsert(&mut actual, id, Time(64), 20000000).unwrap());
    assert!(set_easing(&mut actual, id, Time(63), TransitionEasing::Hold).unwrap());
    assert!(remove(&mut actual, id, Time(64)).unwrap());
    assert!(upsert(&mut actual, id, Time(64), 10000).is_err());
    assert!(remove(&mut actual, id, Time(63)).unwrap());
    assert!(upsert(&mut actual, id, Time(64), 10000).unwrap());
    assert_eq!(
        actual.tracks[0].clips[0].transform.scale.keyframes[0].value,
        -31.5
    );
    assert!(upsert(&mut actual, id, Time(64), 19999999).unwrap());
    assert!(!upsert(&mut actual, id, Time(64), 20000000).unwrap());
}
