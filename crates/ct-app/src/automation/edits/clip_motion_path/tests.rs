use super::*;
use crate::automation::protocol::I64;
use ct_model::{
    Animatable, ClipSource, MediaId, Time,
    timed_layout::{Channels, Guard, Options, Preset, Recipe, Role, Segment, Sequence},
};
fn points() -> Vec<MotionPathPoint> {
    [(0, 0), (100000, 0), (200000, 0)]
        .into_iter()
        .map(|(x, y)| MotionPathPoint {
            x_millipixels: I64(x),
            y_millipixels: I64(y),
        })
        .collect()
}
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
    clip.transform.position.set_at(Time(17), [3.0, -4.0], true);
    clip.transform.scale.value = 2.0;
    clip.transform.rotation.value = -0.0;
    clip.transform.opacity.set_at(Time(31), 0.75, true);
    clip.transform.corner_pin = Some(ct_model::motion::CornerPin::default());
    let mut path = MotionPath::new(vec![[-3.0, 4.0], [9.0, 12.0]], clip.duration);
    path.progress.value = 0.125;
    path.progress.keyframes[0].time = Time(-7);
    path.progress.keyframes[0].value = 0.25;
    path.progress.keyframes[0].easing = Easing::Hold;
    clip.transform.motion_path = Some(path);
    clip.audio.volume.set_at(Time(41), 0.5, true);
    clip.audio.fade_in = Time(101);
    clip.audio.fade_out = Time(203);
    clip.audio.pitch = 3.0;
    clip.audio.keep_pitch = false;
    clip.audio.effects.limiter = Some(ct_model::audio::Limiter::default());
    let partner = timeline.insert_clip(1, clip.clone()).unwrap();
    let id = timeline.insert_clip(0, clip).unwrap();
    timeline.link_clips(&[id, partner]).unwrap();
    (timeline, id)
}
fn own_recipe(clip: &mut Clip) {
    clip.transform.motion_path = None;
    clip.transform.corner_pin = None;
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
        baseline: Channels::capture(clip),
        expected: Channels::capture(clip),
        guard: Guard::capture(clip, [1920, 1080], [1280, 720]).unwrap(),
    });
}
#[test]
fn motion_path_explicit_replacement_easing_model_samples_noop_guards_and_malformed_clear() {
    let (original, id) = fixture();
    let mut actual = original.clone();
    set(&mut actual, id, &points(), TransitionEasing::Linear).unwrap();
    let mut expected = original.clone();
    let mut path = MotionPath::new(
        vec![[0.0, 0.0], [100.0, 0.0], [200.0, 0.0]],
        Time::from_millis(2000),
    );
    path.set_easing(Easing::Linear);
    expected.tracks[0].clips[0].transform.motion_path = Some(path);
    assert_eq!(
        actual, expected,
        "only motion_path; custom old progress is explicitly replaced, partners/clocks/audio/other channels remain"
    );
    let path = actual.tracks[0].clips[0]
        .transform
        .motion_path
        .as_ref()
        .unwrap();
    assert_eq!(path.progress.value, 0.0);
    assert_eq!(path.progress.keyframes[0].time, Time::ZERO);
    assert_eq!(path.progress.keyframes[1].time, Time::from_millis(2000));
    assert_eq!(path.at(Time::from_millis(500)), [43.75, 0.0]);
    assert_eq!(path.at(Time::from_millis(1000)), [100.0, 0.0]);
    set(&mut actual, id, &points(), TransitionEasing::Linear).unwrap();
    assert!(same(&actual, &expected));
    for (wire, model) in [
        (TransitionEasing::Linear, Easing::Linear),
        (TransitionEasing::EaseIn, Easing::EaseIn),
        (TransitionEasing::EaseOut, Easing::EaseOut),
        (TransitionEasing::EaseInOut, Easing::EaseInOut),
        (TransitionEasing::Hold, Easing::Hold),
    ] {
        set(&mut actual, id, &points(), wire).unwrap();
        assert!(
            actual.tracks[0].clips[0]
                .transform
                .motion_path
                .as_ref()
                .unwrap()
                .progress
                .keyframes
                .iter()
                .all(|key| key.easing == model)
        );
    }
    let mut zero_bits = expected.clone();
    zero_bits.tracks[0].clips[0]
        .transform
        .motion_path
        .as_mut()
        .unwrap()
        .points[0][0] = -0.0;
    assert!(!same(&zero_bits, &expected));
    set(&mut zero_bits, id, &points(), TransitionEasing::Linear).unwrap();
    assert_eq!(
        zero_bits.tracks[0].clips[0]
            .transform
            .motion_path
            .as_ref()
            .unwrap()
            .points[0][0]
            .to_bits(),
        0.0_f32.to_bits()
    );
    actual.tracks[0].clips[0].audio.volume.value = f32::NAN;
    actual.tracks[1].clips[0]
        .transform
        .motion_path
        .as_mut()
        .unwrap()
        .progress
        .value = f32::NAN;
    assert!(
        same(&actual, &actual.clone()),
        "unrelated NaN and unaddressed legacy path bits never cause inequality"
    );
    for reason in 0..7 {
        let mut actual = original.clone();
        match reason {
            0 => actual.tracks[0].locked = true,
            1 => {
                let duplicate = actual.tracks[0].clips[0].clone();
                actual.tracks[1].clips.push(duplicate);
            }
            2 => {
                actual.tracks[0].clips[0].source = ClipSource::Media {
                    media: MediaId(71),
                    video_stream: None,
                    audio_stream: Some(4),
                }
            }
            3 => own_recipe(&mut actual.tracks[0].clips[0]),
            4 => {
                actual.tracks[0].clips[0].source = ClipSource::Media {
                    media: MediaId(71),
                    video_stream: None,
                    audio_stream: None,
                }
            }
            5 => actual.tracks[0].clips[0].id = ClipId(0),
            6 => actual.tracks[0].clips.clear(),
            _ => unreachable!(),
        }
        let before = actual.clone();
        assert!(set(&mut actual, id, &points(), TransitionEasing::Linear).is_err());
        assert!(clear(&mut actual, id).is_err());
        assert_eq!(actual, before);
    }
    for (start, duration) in [
        (Time::ZERO, Time::ZERO),
        (Time::ZERO, Time(-1)),
        (Time(i64::MAX), Time(1)),
    ] {
        let mut actual = original.clone();
        actual.tracks[0].clips[0].start = start;
        actual.tracks[0].clips[0].duration = duration;
        let before = actual.clone();
        assert!(set(&mut actual, id, &points(), TransitionEasing::Linear).is_err());
        assert_eq!(actual, before);
        clear(&mut actual, id).unwrap();
        assert!(
            actual.tracks[0].clips[0].transform.motion_path.is_none(),
            "clear performs no duration arithmetic"
        );
    }
    let mut actual = original.clone();
    actual.tracks[0].clips[0].start = Time::ZERO;
    actual.tracks[0].clips[0].duration = Time(i64::MAX);
    set(&mut actual, id, &points(), TransitionEasing::Linear).unwrap();
    let path = actual.tracks[0].clips[0]
        .transform
        .motion_path
        .as_ref()
        .unwrap();
    assert_eq!(path.at(Time(i64::MAX)), [200.0, 0.0]);
    let mut actual = original.clone();
    for count in [0, 1, 65] {
        let invalid = vec![points()[0].clone(); count];
        assert!(set(&mut actual, id, &invalid, TransitionEasing::Linear).is_err());
    }
    set(
        &mut actual,
        id,
        &vec![points()[0].clone(); 64],
        TransitionEasing::Linear,
    )
    .unwrap();
    let path = actual.tracks[0].clips[0]
        .transform
        .motion_path
        .as_mut()
        .unwrap();
    path.points[0] = [f32::NAN, f32::INFINITY];
    path.progress = Animatable {
        value: f32::NAN,
        keyframes: vec![ct_model::Keyframe {
            time: Time(i64::MIN),
            value: f32::INFINITY,
            easing: Easing::Hold,
        }],
    };
    clear(&mut actual, id).unwrap();
    let mut expected = original.clone();
    expected.tracks[0].clips[0].transform.motion_path = None;
    assert_eq!(
        actual, expected,
        "malformed legacy path is removed without evaluation"
    );
    clear(&mut actual, id).unwrap();
    assert_eq!(actual, expected);
}
