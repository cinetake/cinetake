use super::*;
use ct_model::{Clip, ClipSource};
fn fixture() -> (Timeline, ClipId) {
    let mut timeline = Timeline::with_tracks(2);
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([20, 40, 60, 255]),
        Time::ZERO,
        None,
    );
    clip.transform.rotation.value = -7200.0;
    clip.transform.rotation.set_at(Time::ZERO, -0.0, true);
    clip.transform.rotation.keyframes[0].easing = Easing::Linear;
    clip.transform.rotation.set_at(clip.duration, 90.0, true);
    clip.transform.rotation.keyframes[1].easing = Easing::Hold;
    clip.transform
        .position
        .set_at(Time(11), [17.0, -23.0], true);
    clip.transform.scale.set_at(Time(13), 0.75, true);
    clip.transform.opacity.set_at(Time(17), 0.25, true);
    clip.audio.volume.set_at(Time(31), 0.5, true);
    let id = timeline.insert_clip(0, clip).unwrap();
    (timeline, id)
}
#[test]
fn rotation_key_channel_easing_noop_promotion_and_guarded_curve_safety() {
    let (original, id) = fixture();
    let mut timeline = original.clone();
    assert!(!upsert(&mut timeline, id, Time::ZERO, 0).unwrap());
    assert_eq!(
        timeline.tracks[0].clips[0].transform.rotation.keyframes[0]
            .value
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    assert!(!remove(&mut timeline, id, Time(1)).unwrap());
    assert!(!set_easing(&mut timeline, id, Time::ZERO, TransitionEasing::Linear).unwrap());
    assert_eq!(timeline, original);
    assert!(upsert(&mut timeline, id, Time::ZERO, -90000).unwrap());
    assert!(upsert(&mut timeline, id, Time::from_millis(1000), 0).unwrap());
    let mut expected = original.clone();
    let channel = &mut expected.tracks[0].clips[0].transform.rotation;
    channel.set_at(Time::ZERO, -90.0, true);
    channel.set_at(Time::from_millis(1000), 0.0, true);
    assert_eq!(timeline, expected);
    let channel = &timeline.tracks[0].clips[0].transform.rotation;
    assert_eq!(channel.keyframes[0].easing, Easing::Linear);
    assert_eq!(channel.keyframes[1].easing, Easing::EaseInOut);
    assert_eq!(channel.at(Time::from_millis(500)), -45.0);
    assert_eq!(channel.at(Time::from_millis(1500)), 45.0);
    for (wire, model, sample) in [
        (TransitionEasing::Linear, Easing::Linear, 22.5),
        (TransitionEasing::EaseIn, Easing::EaseIn, 1.40625),
        (TransitionEasing::EaseOut, Easing::EaseOut, 52.03125),
        (TransitionEasing::EaseInOut, Easing::EaseInOut, 5.625),
        (TransitionEasing::Hold, Easing::Hold, 0.0),
    ] {
        let mut actual = original.clone();
        assert_eq!(
            set_easing(&mut actual, id, Time::ZERO, wire).unwrap(),
            model != Easing::Linear
        );
        let mut expected = original.clone();
        expected.tracks[0].clips[0].transform.rotation.keyframes[0].easing = model;
        assert_eq!(actual, expected);
        assert_eq!(
            actual.tracks[0].clips[0]
                .transform
                .rotation
                .at(Time::from_millis(500)),
            sample
        );
        assert!(!set_easing(&mut actual, id, Time::ZERO, wire).unwrap());
        assert_eq!(
            actual.tracks[0].clips[0].transform.rotation.keyframes[0]
                .value
                .to_bits(),
            (-0.0_f32).to_bits()
        );
    }
    for time in [Time(-1), Time::from_millis(2000) + Time(1)] {
        assert!(upsert(&mut timeline, id, time, 0).is_err());
        assert!(remove(&mut timeline, id, time).is_err());
        assert!(set_easing(&mut timeline, id, time, TransitionEasing::Hold).is_err());
    }
    for value in [i64::MIN, -3600001, 3600001, i64::MAX] {
        assert!(upsert(&mut timeline, id, Time::ZERO, value).is_err());
    }
    assert!(matches!(
        set_easing(&mut timeline, id, Time(1), TransitionEasing::Hold),
        Err(EditError::NotFound)
    ));
    assert!(upsert(&mut timeline, ClipId(0), Time::ZERO, 0).is_err());
    assert!(remove(&mut timeline, ClipId(u64::MAX), Time::ZERO).is_err());
    assert_eq!(timeline, expected);
    assert!(super::super::clip_scalar_pose::set_rotation(&mut timeline, id, 0).is_err());
    for value in [-3600000, 3600000] {
        let mut actual = original.clone();
        assert!(upsert(&mut actual, id, Time::ZERO, value).unwrap());
        assert_eq!(
            actual.tracks[0].clips[0].transform.rotation.keyframes[0].value,
            value as f32 / 1000.0
        );
    }
    for time in [Time::from_millis(1000), Time::ZERO, Time::from_millis(2000)] {
        assert!(remove(&mut timeline, id, time).unwrap());
    }
    let mut expected = original.clone();
    expected.tracks[0].clips[0].transform.rotation = Animatable::constant(90.0);
    assert_eq!(timeline, expected);
    // All three paths refuse before equality, without repairing malformed data.
    for reason in 0..10 {
        let mut actual = original.clone();
        match reason {
            0 => actual.tracks[0].locked = true,
            1 => {
                let duplicate = actual.tracks[0].clips[0].clone();
                actual.tracks[1].clips.push(duplicate);
            }
            2 => {
                actual.tracks[0].clips[0].source = ClipSource::Media {
                    media: ct_model::MediaId(1),
                    video_stream: None,
                    audio_stream: Some(0),
                }
            }
            3 => actual.tracks[0].clips[0].duration = Time::ZERO,
            4 => actual.tracks[0].clips[0].transform.rotation.value = f32::NAN,
            5 => actual.tracks[0].clips[0].transform.rotation.keyframes[0].value = f32::INFINITY,
            6 => actual.tracks[0].clips[0].transform.rotation.keyframes[1].time = Time::ZERO,
            7 => actual.tracks[0].clips[0]
                .transform
                .rotation
                .keyframes
                .reverse(),
            8 => actual.tracks[0].clips[0].transform.rotation.keyframes[0].time = Time(-1),
            9 => {
                actual.tracks[0].clips[0].transform.rotation.keyframes[1].time =
                    Time::from_millis(2000) + Time(1)
            }
            _ => unreachable!(),
        }
        let before = serde_json::to_vec(&actual).unwrap();
        assert!(upsert(&mut actual, id, Time::ZERO, 0).is_err());
        assert!(remove(&mut actual, id, Time(1)).is_err());
        assert!(set_easing(&mut actual, id, Time::ZERO, TransitionEasing::Linear).is_err());
        assert_eq!(serde_json::to_vec(&actual).unwrap(), before);
    }
    let mut actual = original.clone();
    let clip = &mut actual.tracks[0].clips[0];
    clip.source = ClipSource::Media {
        media: ct_model::MediaId(71),
        video_stream: Some(2),
        audio_stream: None,
    };
    use ct_model::timed_layout::{
        Channels, Guard, Options, Preset, Recipe, Role, Segment, Sequence,
    };
    let recipe = Recipe {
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
    };
    recipe.validate().unwrap();
    clip.timed_layout = Some(recipe);
    let before = actual.clone();
    assert!(upsert(&mut actual, id, Time::ZERO, 0).is_err());
    assert!(remove(&mut actual, id, Time(1)).is_err());
    assert!(set_easing(&mut actual, id, Time::ZERO, TransitionEasing::Linear).is_err());
    assert_eq!(actual, before);
    actual.tracks[0].clips[0].timed_layout = None;
    assert!(!upsert(&mut actual, id, Time::ZERO, 0).unwrap());
    let channel = &mut actual.tracks[0].clips[0].transform.rotation;
    channel.keyframes.clear();
    for index in 0..65 {
        channel.set_at(Time(index), 7200.0, true);
    }
    assert!(upsert(&mut actual, id, Time(65), 0).is_err());
    assert!(upsert(&mut actual, id, Time(64), 0).unwrap());
    assert!(set_easing(&mut actual, id, Time(64), TransitionEasing::Hold).unwrap());
    assert!(remove(&mut actual, id, Time(64)).unwrap());
    assert!(upsert(&mut actual, id, Time(64), 0).is_err());
    assert!(remove(&mut actual, id, Time(63)).unwrap());
    assert!(upsert(&mut actual, id, Time(64), 0).unwrap());
}
