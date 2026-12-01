use super::*;
use ct_model::{Animatable, Clip, ClipSource, Keyframe, motion::MotionPath, timed_layout};

fn fixture() -> (Timeline, ClipId) {
    let mut timeline = Timeline::with_tracks(2);
    let mut clip = Clip::new(
        Time(17),
        Time::from_millis(2000),
        ClipSource::Color([20, 40, 60, 255]),
        Time(7),
        None,
    );
    clip.transform.motion_path = Some(MotionPath {
        points: vec![[-0.0, f32::INFINITY], [f32::from_bits(0x7fc00017), 2.0]],
        progress: Animatable {
            value: -0.0,
            keyframes: vec![
                Keyframe {
                    time: Time(i64::MAX),
                    value: f32::from_bits(0x7fc00023),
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
            ],
        },
    });
    clip.transform.position.set_at(Time(13), [17.0, 23.0], true);
    clip.audio.volume.value = f32::NAN;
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
fn path_easing_updates_every_key_only_and_keeps_legacy_bits_empty_path_and_guarded_refusals() {
    let (original, id) = fixture();
    for (wire, model) in [
        (TransitionEasing::Linear, Easing::Linear),
        (TransitionEasing::EaseIn, Easing::EaseIn),
        (TransitionEasing::EaseOut, Easing::EaseOut),
        (TransitionEasing::EaseInOut, Easing::EaseInOut),
        (TransitionEasing::Hold, Easing::Hold),
    ] {
        let mut actual = original.clone();
        assert!(set(&mut actual, id, wire).unwrap());
        let mut expected = original.clone();
        expected.tracks[0].clips[0]
            .transform
            .motion_path
            .as_mut()
            .unwrap()
            .set_easing(model);
        assert!(super::super::clip_motion_path::same(&actual, &expected));
        assert_eq!(format!("{actual:?}"), format!("{expected:?}"));
        let path = actual.tracks[0].clips[0]
            .transform
            .motion_path
            .as_ref()
            .unwrap();
        assert_eq!(path.progress.value.to_bits(), (-0.0_f32).to_bits());
        assert_eq!(path.points[1][0].to_bits(), 0x7fc00017);
        assert_eq!(path.progress.keyframes[0].value.to_bits(), 0x7fc00023);
        assert_eq!(
            path.progress.keyframes[2].value.to_bits(),
            (-0.0_f32).to_bits()
        );
        assert_eq!(
            path.progress
                .keyframes
                .iter()
                .map(|key| key.time)
                .collect::<Vec<_>>(),
            vec![Time(i64::MAX), Time(i64::MIN), Time(i64::MIN)]
        );
        assert!(!set(&mut actual, id, wire).unwrap());
    }
    let mut actual = original.clone();
    let path = actual.tracks[0].clips[0]
        .transform
        .motion_path
        .as_mut()
        .unwrap();
    path.points.clear();
    path.progress.keyframes.clear();
    path.progress.value = f32::NAN;
    let before = actual.clone();
    assert!(!set(&mut actual, id, TransitionEasing::Hold).unwrap());
    assert!(super::super::clip_motion_path::same(&actual, &before));
    let mut actual = original.clone();
    let path = actual.tracks[0].clips[0]
        .transform
        .motion_path
        .as_mut()
        .unwrap();
    path.progress.keyframes = vec![path.progress.keyframes[0]; 65];
    assert!(set(&mut actual, id, TransitionEasing::EaseIn).unwrap());
    assert!(
        actual.tracks[0].clips[0]
            .transform
            .motion_path
            .as_ref()
            .unwrap()
            .progress
            .keyframes
            .iter()
            .all(|key| key.easing == Easing::EaseIn)
    );
    for reason in 0..7 {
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
            5 => actual.tracks[0].clips[0].transform.motion_path = None,
            6 => {
                let clip = &mut actual.tracks[0].clips[0];
                clip.timed_layout = Some(recipe(clip));
            }
            _ => unreachable!(),
        }
        let before = actual.clone();
        let debug = format!("{actual:?}");
        assert!(set(&mut actual, id, TransitionEasing::Linear).is_err());
        assert!(super::super::clip_motion_path::same(&actual, &before));
        assert_eq!(format!("{actual:?}"), debug);
    }
    let mut actual = original.clone();
    for missing in [ClipId(0), ClipId(u64::MAX)] {
        assert_eq!(
            set(&mut actual, missing, TransitionEasing::Hold),
            Err(EditError::NotFound)
        );
    }
    assert!(super::super::clip_motion_path::same(&actual, &original));
}
