use super::*;
use crate::automation::protocol::TransitionEasing;
use ct_model::{
    Clip, ClipSource, MediaId,
    animation::Easing,
    audio::{Compressor, Limiter, NoiseRemoval, Normalize},
    timed_layout::{Channels, Guard, Options, Preset, Recipe, Role, Segment, Sequence},
};
fn fixture() -> (Timeline, ClipId) {
    let mut timeline = Timeline::with_tracks(2);
    let mut clip = Clip::new(
        Time(19),
        Time::from_millis(2000),
        ClipSource::Media {
            media: MediaId(71),
            video_stream: Some(2),
            audio_stream: Some(4),
        },
        Time(37),
        Some(Time::from_millis(10000)),
    );
    clip.audio.volume.value = -7.5;
    clip.audio.volume.set_at(Time::ZERO, -0.0, true);
    clip.audio.volume.keyframes[0].easing = Easing::Linear;
    clip.audio.volume.set_at(clip.duration, 9.0, true);
    clip.audio.volume.keyframes[1].easing = Easing::Hold;
    clip.audio.fade_in = Time(101);
    clip.audio.fade_out = Time(203);
    clip.audio.pitch = 3.0;
    clip.audio.keep_pitch = false;
    clip.audio.effects.noise_removal = Some(NoiseRemoval { amount: 0.25 });
    clip.audio.effects.normalize = Some(Normalize { peak_db: -2.0 });
    clip.audio.effects.compressor = Some(Compressor::default());
    clip.audio.effects.limiter = Some(Limiter::default());
    clip.transform.position.set_at(Time(17), [3.0, -4.0], true);
    clip.transform.rotation.set_at(Time(31), 12.5, true);
    clip.transform.opacity.set_at(Time(43), 0.75, true);
    clip.timed_layout = Some(Recipe {
        role: Role::Screen,
        sequence: Sequence {
            duration: clip.duration,
            segments: vec![Segment {
                start: Time::ZERO,
                preset: Preset::PictureInPicture,
                transition: Time::ZERO,
                easing: Easing::Hold,
            }],
            options: Options::default(),
        },
        local_start: Time::ZERO,
        baseline: Channels::capture(&clip),
        expected: Channels::capture(&clip),
        guard: Guard::capture(&clip, [1920, 1080], [1280, 720]).unwrap(),
    });
    let partner = timeline.insert_clip(1, clip.clone()).unwrap();
    let id = timeline.insert_clip(0, clip).unwrap();
    timeline.link_clips(&[id, partner]).unwrap();
    (timeline, id)
}
#[test]
fn gain_key_model_samples_easing_noop_recipe_other_audio_fields_and_safety_budget() {
    let (mut timeline, id) = fixture();
    let original = timeline.clone();
    assert!(!upsert(&mut timeline, id, Time::ZERO, 0).unwrap());
    assert_eq!(
        timeline.tracks[0].clips[0].audio.volume.keyframes[0]
            .value
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    assert!(!remove(&mut timeline, id, Time(1)).unwrap());
    assert_eq!(timeline, original);
    assert_eq!(
        easing(&mut timeline, id, Time(1), TransitionEasing::Linear),
        Err(EditError::NotFound)
    );
    assert!(upsert(&mut timeline, id, Time::ZERO, 250000).unwrap());
    assert!(upsert(&mut timeline, id, Time::from_millis(1000), 500000).unwrap());
    assert_eq!(
        timeline.tracks[0].clips[0].audio.volume.keyframes[2].value, 9.0,
        "unaddressed finite above-UI key stays exact"
    );
    assert!(upsert(&mut timeline, id, Time::from_millis(2000), 1000000).unwrap());
    let channel = &timeline.tracks[0].clips[0].audio.volume;
    assert_eq!(
        channel
            .keyframes
            .iter()
            .map(|key| key.easing)
            .collect::<Vec<_>>(),
        vec![Easing::Linear, Easing::EaseInOut, Easing::Hold]
    );
    assert_eq!(
        channel.value, -7.5,
        "finite saved base stays outside UI bounds"
    );
    assert_eq!(channel.at(Time::from_millis(500)), 0.375);
    assert_eq!(channel.at(Time::from_millis(1500)), 0.75);
    for (wire, model, midpoint) in [
        (TransitionEasing::Linear, Easing::Linear, 0.375),
        (TransitionEasing::EaseIn, Easing::EaseIn, 0.28125),
        (TransitionEasing::EaseOut, Easing::EaseOut, 0.46875),
        (TransitionEasing::EaseInOut, Easing::EaseInOut, 0.375),
        (TransitionEasing::Hold, Easing::Hold, 0.25),
    ] {
        easing(&mut timeline, id, Time::ZERO, wire).unwrap();
        assert_eq!(
            timeline.tracks[0].clips[0].audio.volume.keyframes[0].easing,
            model
        );
        assert_eq!(
            timeline.tracks[0].clips[0]
                .audio
                .volume
                .at(Time::from_millis(500)),
            midpoint
        );
        assert!(!easing(&mut timeline, id, Time::ZERO, wire).unwrap());
    }
    let mut expected = original.clone();
    expected.tracks[0].clips[0].audio.volume = timeline.tracks[0].clips[0].audio.volume.clone();
    assert_eq!(
        timeline, expected,
        "only volume; recipe, transforms, audio effects, partners, streams and clocks remain exact"
    );
    for time in [Time::from_millis(1000), Time::ZERO, Time::from_millis(2000)] {
        assert!(remove(&mut timeline, id, time).unwrap());
    }
    expected.tracks[0].clips[0].audio.volume = Animatable::constant(1.0);
    assert_eq!(
        timeline, expected,
        "last-key removal uses normal constant promotion"
    );
    for reason in 0..12 {
        let mut actual = original.clone();
        match reason {
            0 => actual.tracks[0].locked = true,
            1 => {
                let duplicate = actual.tracks[0].clips[0].clone();
                actual.tracks[1].clips.push(duplicate);
            }
            2 => actual.tracks[0].clips[0].source = ClipSource::Color([1, 2, 3, 255]),
            3 => actual.tracks[0].clips[0].duration = Time::ZERO,
            4 => actual.tracks[0].clips[0].audio.volume.value = f32::NAN,
            5 => actual.tracks[0].clips[0].audio.volume.keyframes[1].time = Time::ZERO,
            6 => actual.tracks[0].clips[0].audio.volume.keyframes.reverse(),
            7 => actual.tracks[0].clips[0].audio.volume.keyframes[0].time = Time(-1),
            8 => {
                actual.tracks[0].clips[0].audio.volume.keyframes[1].time =
                    Time::from_millis(2000) + Time(1)
            }
            9 => actual.tracks[0].clips[0].audio.volume.keyframes[1].value = f32::INFINITY,
            10 => actual.tracks[0].clips[0].audio.volume.value = f32::NEG_INFINITY,
            11 => actual.tracks[0].clips[0].duration = Time(-1),
            _ => unreachable!(),
        }
        let before = serde_json::to_vec(&actual).unwrap();
        assert!(
            upsert(&mut actual, id, Time::ZERO, 0).is_err(),
            "guard{reason} before equality"
        );
        assert!(remove(&mut actual, id, Time(1)).is_err());
        assert!(easing(&mut actual, id, Time::ZERO, TransitionEasing::Linear).is_err());
        assert_eq!(serde_json::to_vec(&actual).unwrap(), before);
    }
    let mut actual = original.clone();
    for time in [Time(-1), Time::from_millis(2000) + Time(1)] {
        assert!(upsert(&mut actual, id, time, 0).is_err());
        assert!(remove(&mut actual, id, time).is_err());
        assert!(easing(&mut actual, id, time, TransitionEasing::Hold).is_err());
    }
    assert!(upsert(&mut actual, id, Time::ZERO, 4000001).is_err());
    assert_eq!(
        upsert(&mut actual, ClipId(0), Time::ZERO, 0),
        Err(EditError::NotFound)
    );
    assert_eq!(
        remove(&mut actual, ClipId(u64::MAX), Time::ZERO),
        Err(EditError::NotFound)
    );
    assert_eq!(actual, original);
    let channel = &mut actual.tracks[0].clips[0].audio.volume;
    channel.keyframes.clear();
    for index in 0..65 {
        channel.set_at(Time(index), 0.5, true);
    }
    assert!(upsert(&mut actual, id, Time(65), 0).is_err());
    assert!(upsert(&mut actual, id, Time(64), 4000000).unwrap());
    assert!(easing(&mut actual, id, Time(64), TransitionEasing::Hold).unwrap());
    assert!(remove(&mut actual, id, Time(64)).unwrap());
    assert!(upsert(&mut actual, id, Time(64), 0).is_err());
    assert!(remove(&mut actual, id, Time(63)).unwrap());
    assert!(upsert(&mut actual, id, Time(64), 0).unwrap());
    let mut zero_bits = actual.clone();
    zero_bits.tracks[0].clips[0].audio.volume.value = -0.0;
    actual.tracks[0].clips[0].audio.volume.value = 0.0;
    assert!(
        !same(&actual, &zero_bits),
        "same-channel comparison is bitwise"
    );
    actual.tracks[1].clips[0].transform.rotation.value = f32::NAN;
    assert!(
        same(&actual, &actual.clone()),
        "unrelated legacy NaN is ignored"
    );
}
