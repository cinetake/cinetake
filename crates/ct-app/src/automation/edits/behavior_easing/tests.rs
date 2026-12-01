use super::*;
use ct_model::{
    Animatable, Clip, ClipSource, Keyframe,
    behavior::{Behavior, BehaviorKind, BehaviorPhase},
    timed_layout,
};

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
fn fixture() -> (Timeline, ClipId) {
    let mut timeline = Timeline::with_tracks(2);
    let mut clip = Clip::new(
        Time(17),
        Time::from_millis(2000),
        ClipSource::Color([20, 40, 60, 255]),
        Time(7),
        None,
    );
    let mut behavior = Behavior::new(BehaviorKind::Fade, BehaviorPhase::Entry, clip.duration);
    behavior.amount = f32::from_bits(0x7fc00017);
    behavior.cycles = -0.0;
    behavior.progress.value = -0.0;
    behavior.progress.keyframes = vec![
        Keyframe {
            time: Time(i64::MAX),
            value: f32::NAN,
            easing: Easing::Hold,
        },
        Keyframe {
            time: Time(i64::MIN),
            value: f32::INFINITY,
            easing: Easing::Linear,
        },
        Keyframe {
            time: Time(i64::MIN),
            value: -0.0,
            easing: Easing::EaseOut,
        },
    ];
    clip.transform.behaviors = vec![behavior.clone(), behavior];
    let mut empty = clip.transform.behaviors[0].clone();
    empty.progress = Animatable::constant(f32::NAN);
    clip.transform.behaviors.push(empty);
    clip.transform.position.set_at(Time(13), [17.0, 23.0], true);
    clip.audio.volume.value = f32::NAN;
    clip.timed_layout = Some(recipe(&clip));
    let id = timeline.insert_clip(0, clip).unwrap();
    (timeline, id)
}

#[test]
fn behavior_easing_touches_all_existing_key_easings_only_without_reading_clock_policy_or_layout() {
    let (original, id) = fixture();
    for (wire, model) in [
        (TransitionEasing::Linear, Easing::Linear),
        (TransitionEasing::EaseIn, Easing::EaseIn),
        (TransitionEasing::EaseOut, Easing::EaseOut),
        (TransitionEasing::EaseInOut, Easing::EaseInOut),
        (TransitionEasing::Hold, Easing::Hold),
    ] {
        let mut actual = original.clone();
        assert!(set(&mut actual, id, 0, wire).unwrap());
        let mut expected = original.clone();
        for key in &mut expected.tracks[0].clips[0].transform.behaviors[0]
            .progress
            .keyframes
        {
            key.easing = model;
        }
        assert!(super::super::clip_behaviors::same(&actual, &expected));
        assert_eq!(format!("{actual:?}"), format!("{expected:?}"));
        let row = &actual.tracks[0].clips[0].transform.behaviors[0];
        assert_eq!(row.amount.to_bits(), 0x7fc00017);
        assert_eq!(row.cycles.to_bits(), (-0.0_f32).to_bits());
        assert_eq!(row.progress.value.to_bits(), (-0.0_f32).to_bits());
        assert_eq!(
            row.progress
                .keyframes
                .iter()
                .map(|k| k.time)
                .collect::<Vec<_>>(),
            vec![Time(i64::MAX), Time(i64::MIN), Time(i64::MIN)]
        );
        assert!(!set(&mut actual, id, 0, wire).unwrap());
        let before = actual.clone();
        assert!(!set(&mut actual, id, 2, wire).unwrap());
        assert!(super::super::clip_behaviors::same(&actual, &before));
    }
    let mut actual = original.clone();
    actual.tracks[0].clips[0].transform.behaviors.resize(
        36,
        original.tracks[0].clips[0].transform.behaviors[0].clone(),
    );
    assert!(
        set(&mut actual, id, 35, TransitionEasing::EaseIn).unwrap(),
        "row index above32 may update"
    );
    for index in [36, u64::MAX] {
        assert_eq!(
            set(&mut actual, id, index, TransitionEasing::Hold),
            Err(EditError::NotFound)
        );
    }
    for reason in 0..5 {
        let mut actual = original.clone();
        match reason {
            0 => actual.tracks[0].locked = true,
            1 => {
                let copy = actual.tracks[0].clips[0].clone();
                actual.tracks[1].clips.push(copy);
            }
            2 => actual.tracks[0].clips[0].duration = Time::ZERO,
            3 => actual.tracks[0].clips[0].duration = Time(-1),
            4 => {
                actual.tracks[0].clips[0].source = ClipSource::Media {
                    media: ct_model::MediaId(7),
                    video_stream: None,
                    audio_stream: Some(0),
                }
            }
            _ => unreachable!(),
        }
        let before = format!("{actual:?}");
        assert!(set(&mut actual, id, 2, TransitionEasing::Linear).is_err());
        assert_eq!(format!("{actual:?}"), before);
    }
    let mut actual = original.clone();
    for missing in [ClipId(0), ClipId(u64::MAX)] {
        assert_eq!(
            set(&mut actual, missing, 0, TransitionEasing::Hold),
            Err(EditError::NotFound)
        );
    }
    assert!(super::super::clip_behaviors::same(&actual, &original));
}
