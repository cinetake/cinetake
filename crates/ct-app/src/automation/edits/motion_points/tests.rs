use super::*;
use ct_model::{
    Animatable, Clip, ClipSource, Easing, Keyframe, MediaId, Time,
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
    clip.transform.position.set_at(Time(17), [3.0, -4.0], true);
    clip.audio.fade_in = Time(101);
    clip.audio.keep_pitch = false;
    clip.transform.motion_path = Some(MotionPath {
        points: vec![[-0.0, 0.0], [200.0, 0.0]],
        progress: Animatable {
            value: f32::from_bits(0x7fc01234),
            keyframes: vec![
                Keyframe {
                    time: Time(i64::MAX),
                    value: f32::INFINITY,
                    easing: Easing::Hold,
                },
                Keyframe {
                    time: Time(-7),
                    value: -0.0,
                    easing: Easing::EaseIn,
                },
            ],
        },
    });
    let partner = timeline.insert_clip(1, clip.clone()).unwrap();
    let id = timeline.insert_clip(0, clip).unwrap();
    timeline.link_clips(&[id, partner]).unwrap();
    (timeline, id)
}
#[test]
fn motion_point_geometry_preserves_complete_legacy_progress_zero_bits_caps_and_guarded_targets() {
    let (original, id) = fixture();
    let mut actual = original.clone();
    set(&mut actual, id, 0, 0, 10000).unwrap();
    assert_eq!(
        actual.tracks[0].clips[0]
            .transform
            .motion_path
            .as_ref()
            .unwrap()
            .points[0][0]
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    insert(&mut actual, id, 1, 100000, 20000).unwrap();
    remove(&mut actual, id, 2).unwrap();
    let mut expected = original.clone();
    expected.tracks[0].clips[0]
        .transform
        .motion_path
        .as_mut()
        .unwrap()
        .points = vec![[-0.0, 10.0], [100.0, 20.0]];
    assert_eq!(
        serde_json::to_vec(&actual).unwrap(),
        serde_json::to_vec(&expected).unwrap()
    );
    assert!(super::super::clip_motion_path::same(&actual, &expected));
    let progress = &actual.tracks[0].clips[0]
        .transform
        .motion_path
        .as_ref()
        .unwrap()
        .progress;
    assert_eq!(progress.value.to_bits(), 0x7fc01234);
    assert_eq!(progress.keyframes[0].time, Time(i64::MAX));
    assert_eq!(progress.keyframes[1].time, Time(-7));
    assert_eq!(progress.keyframes[1].value.to_bits(), (-0.0_f32).to_bits());
    let before = actual.clone();
    insert(&mut actual, id, 0, 1, 2).unwrap();
    remove(&mut actual, id, 0).unwrap();
    assert!(super::super::clip_motion_path::same(&before, &actual));
    remove(&mut actual, id, 0).unwrap();
    remove(&mut actual, id, 0).unwrap();
    let path = actual.tracks[0].clips[0]
        .transform
        .motion_path
        .as_ref()
        .unwrap();
    assert!(path.points.is_empty());
    assert_eq!(path.progress.value.to_bits(), 0x7fc01234);
    assert_eq!(remove(&mut actual, id, 0), Err(EditError::NotFound));
    insert(&mut actual, id, 0, 0, 0).unwrap();
    for reason in 0..6 {
        let mut actual = original.clone();
        match reason {
            0 => actual.tracks[0].locked = true,
            1 => {
                let dup = actual.tracks[0].clips[0].clone();
                actual.tracks[1].clips.push(dup);
            }
            2 => actual.tracks[0].clips[0].transform.motion_path = None,
            3 => {
                actual.tracks[0].clips[0].source = ClipSource::Media {
                    media: MediaId(71),
                    video_stream: None,
                    audio_stream: Some(4),
                }
            }
            4 => {
                let clip = &mut actual.tracks[0].clips[0];
                clip.transform.motion_path = None;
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
            5 => actual.tracks[0].clips[0].id = ClipId(0),
            _ => unreachable!(),
        }
        let before = serde_json::to_vec(&actual).unwrap();
        assert!(set(&mut actual, id, 0, 0, 0).is_err());
        assert!(insert(&mut actual, id, 0, 0, 0).is_err());
        assert!(remove(&mut actual, id, 0).is_err());
        assert_eq!(serde_json::to_vec(&actual).unwrap(), before);
    }
    let mut actual = original.clone();
    assert!(set(&mut actual, id, u64::MAX, 0, 0).is_err());
    assert!(insert(&mut actual, id, 3, 0, 0).is_err());
    assert!(remove(&mut actual, id, 2).is_err());
    assert!(set(&mut actual, id, 0, -100000001, 0).is_err());
    actual.tracks[0].clips[0]
        .transform
        .motion_path
        .as_mut()
        .unwrap()
        .points = vec![[1.0, 2.0]; 65];
    assert!(insert(&mut actual, id, 65, 0, 0).is_err());
    set(&mut actual, id, 64, 0, 0).unwrap();
    remove(&mut actual, id, 64).unwrap();
    assert!(insert(&mut actual, id, 64, 0, 0).is_err());
    remove(&mut actual, id, 63).unwrap();
    insert(&mut actual, id, 63, 0, 0).unwrap();
    actual.tracks[0].clips[0].duration = Time(i64::MIN);
    set(&mut actual, id, 0, 1, 2).unwrap();
    assert_eq!(
        actual.tracks[0].clips[0]
            .transform
            .motion_path
            .as_ref()
            .unwrap()
            .progress
            .value
            .to_bits(),
        0x7fc01234,
        "no progress/duration arithmetic"
    );
}
