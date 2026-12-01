use super::*;
use ct_model::{Clip, ClipSource, timed_layout};

fn fixture() -> (Timeline, ClipId) {
    let mut timeline = Timeline::with_tracks(2);
    let mut clip = Clip::new(
        Time(37),
        Time::from_millis(2000),
        ClipSource::Color([20, 40, 60, 255]),
        Time(19),
        Some(Time::from_millis(4000)),
    );
    clip.transform.position.value = [-0.0, 7.25];
    clip.transform
        .position
        .set_at(Time::ZERO, [-0.0, 0.0], true);
    clip.transform.position.keyframes[0].easing = Easing::Linear;
    clip.transform
        .position
        .set_at(Time::from_millis(2000), [100.0, -200.0], true);
    clip.transform.position.keyframes[1].easing = Easing::Hold;
    clip.transform.opacity.set_at(Time(11), 0.25, true);
    clip.audio.volume.set_at(Time(17), 0.75, true);
    let id = timeline.insert_clip(0, clip).unwrap();
    (timeline, id)
}

fn recipe(clip: &Clip) -> timed_layout::Recipe {
    let channels = timed_layout::Channels::capture(clip);
    timed_layout::Recipe {
        role: timed_layout::Role::Screen,
        sequence: timed_layout::Sequence {
            duration: clip.duration,
            segments: vec![timed_layout::Segment {
                start: Time::ZERO,
                preset: timed_layout::Preset::ScreenOnly,
                transition: Time::ZERO,
                easing: Easing::Linear,
            }],
            options: timed_layout::Options::default(),
        },
        local_start: Time::ZERO,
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
fn position_keys_keep_channel_bits_model_semantics_locks_layout_and_curve_admission() {
    let (mut timeline, id) = fixture();
    let original = timeline.clone();
    assert!(!upsert(&mut timeline, id, Time::ZERO, 0, 0).unwrap());
    assert!(!remove(&mut timeline, id, Time(1)).unwrap());
    assert!(!set_easing(&mut timeline, id, Time::ZERO, TransitionEasing::Linear).unwrap());
    assert!(same(&original, &timeline));
    assert_eq!(
        timeline.tracks[0].clips[0].transform.position.keyframes[0].value[0].to_bits(),
        (-0.0_f32).to_bits()
    );
    assert_eq!(
        set_easing(&mut timeline, id, Time(1), TransitionEasing::Hold),
        Err(EditError::NotFound)
    );
    assert!(upsert(&mut timeline, id, Time::ZERO, 25000, -50000).unwrap());
    assert!(upsert(&mut timeline, id, Time::from_millis(1000), 50000, -100000).unwrap());
    assert!(!same(&original, &timeline));
    let channel = &timeline.tracks[0].clips[0].transform.position;
    assert_eq!(
        channel
            .keyframes
            .iter()
            .map(|key| key.easing)
            .collect::<Vec<_>>(),
        vec![Easing::Linear, Easing::EaseInOut, Easing::Hold]
    );
    assert_eq!(channel.at(Time::from_millis(500)), [37.5, -75.0]);
    let mut expected = original.clone();
    expected.tracks[0].clips[0].transform.position = channel.clone();
    assert_eq!(timeline, expected);
    assert!(set_easing(&mut timeline, id, Time::ZERO, TransitionEasing::Hold).unwrap());
    assert_eq!(
        timeline.tracks[0].clips[0]
            .transform
            .position
            .at(Time::from_millis(500)),
        [25.0, -50.0]
    );
    for time in [Time::from_millis(1000), Time::ZERO, Time::from_millis(2000)] {
        assert!(remove(&mut timeline, id, time).unwrap());
    }
    expected.tracks[0].clips[0].transform.position = Animatable::constant([100.0, -200.0]);
    assert_eq!(timeline, expected);
    for reason in 0..11 {
        let mut actual = original.clone();
        match reason {
            0 => actual.tracks[0].locked = true,
            1 => {
                let copy = actual.tracks[0].clips[0].clone();
                actual.tracks[1].clips.push(copy);
            }
            2 => {
                actual.tracks[0].clips[0].source = ClipSource::Media {
                    media: ct_model::MediaId(1),
                    video_stream: None,
                    audio_stream: Some(0),
                }
            }
            3 => actual.tracks[0].clips[0].duration = Time::ZERO,
            4 => actual.tracks[0].clips[0].transform.position.value[1] = f32::NAN,
            5 => actual.tracks[0].clips[0].transform.position.keyframes[1].value[0] = f32::INFINITY,
            6 => actual.tracks[0].clips[0].transform.position.keyframes[1].time = Time::ZERO,
            7 => actual.tracks[0].clips[0]
                .transform
                .position
                .keyframes
                .reverse(),
            8 => actual.tracks[0].clips[0].transform.position.keyframes[0].time = Time(-1),
            9 => actual.tracks[0].clips[0].transform.position.keyframes[1].time += Time(1),
            10 => {
                let clip = &mut actual.tracks[0].clips[0];
                clip.timed_layout = Some(recipe(clip));
            }
            _ => unreachable!(),
        }
        let before = serde_json::to_vec(&actual).unwrap();
        assert!(
            upsert(&mut actual, id, Time::ZERO, 0, 0).is_err(),
            "guard {reason}"
        );
        assert!(remove(&mut actual, id, Time(1)).is_err(), "guard {reason}");
        assert!(
            set_easing(&mut actual, id, Time::ZERO, TransitionEasing::Linear).is_err(),
            "guard {reason}"
        );
        assert_eq!(serde_json::to_vec(&actual).unwrap(), before);
    }
    for time in [Time(-1), Time::from_millis(2000) + Time(1)] {
        assert!(upsert(&mut timeline, id, time, 0, 0).is_err());
        assert!(remove(&mut timeline, id, time).is_err());
    }
    assert!(upsert(&mut timeline, id, Time::ZERO, -100000001, 0).is_err());
    assert!(upsert(&mut timeline, id, Time::ZERO, 0, 100000001).is_err());
    assert_eq!(
        remove(&mut timeline, ClipId(0), Time::ZERO),
        Err(EditError::NotFound)
    );
    assert_eq!(
        remove(&mut timeline, ClipId(u64::MAX), Time::ZERO),
        Err(EditError::NotFound)
    );
    for index in 0..65 {
        timeline.tracks[0].clips[0]
            .transform
            .position
            .set_at(Time(index), [1.0, 2.0], true);
    }
    assert!(upsert(&mut timeline, id, Time(65), 0, 0).is_err());
    assert!(upsert(&mut timeline, id, Time(64), 100000000, -100000000).unwrap());
    assert!(!upsert(&mut timeline, id, Time(64), 99999999, -100000000).unwrap());
    assert!(remove(&mut timeline, id, Time(64)).unwrap());
    assert!(upsert(&mut timeline, id, Time(64), 0, 0).is_err());
    assert!(remove(&mut timeline, id, Time(63)).unwrap());
    assert!(upsert(&mut timeline, id, Time(64), 0, 0).unwrap());
    let mut legacy = timeline.clone();
    legacy.tracks[0].clips[0].audio.volume.value = f32::NAN;
    assert!(same(&timeline, &legacy));
    legacy.tracks[0].clips[0].transform.position.value[0] = -0.0;
    timeline.tracks[0].clips[0].transform.position.value[0] = 0.0;
    assert!(!same(&timeline, &legacy));
}
