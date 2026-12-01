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
    clip.transform.opacity.set_at(Time::ZERO, -0.0, true);
    clip.transform.opacity.keyframes[0].easing = Easing::Linear;
    clip.transform
        .opacity
        .set_at(Time::from_millis(2000), 1.0, true);
    clip.transform.opacity.keyframes[1].easing = Easing::Hold;
    clip.transform.rotation.set_at(Time(11), 17.0, true);
    clip.audio.volume.set_at(Time(31), 0.25, true);
    let id = timeline.insert_clip(0, clip).unwrap();
    (timeline, id)
}
#[test]
fn opacity_key_easing_changes_only_existing_easing_all_five_samples_and_guarded_refusals() {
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
            set(&mut actual, id, Time::ZERO, wire).unwrap(),
            model != Easing::Linear
        );
        let mut expected = original.clone();
        expected.tracks[0].clips[0].transform.opacity.keyframes[0].easing = model;
        assert_eq!(actual, expected);
        let channel = &actual.tracks[0].clips[0].transform.opacity;
        assert_eq!(channel.keyframes[0].value.to_bits(), (-0.0_f32).to_bits());
        assert_eq!(channel.at(Time::from_millis(500)), sample);
        assert!(!set(&mut actual, id, Time::ZERO, wire).unwrap());
        assert_eq!(actual, expected);
    }
    let mut actual = original.clone();
    assert!(set(&mut actual, id, Time(1), TransitionEasing::Hold).is_err());
    for time in [Time(-1), Time::from_millis(2000) + Time(1)] {
        assert!(set(&mut actual, id, time, TransitionEasing::Hold).is_err());
    }
    assert!(set(&mut actual, ClipId(0), Time::ZERO, TransitionEasing::Linear).is_err());
    assert_eq!(actual, original);
    for reason in 0..5 {
        let mut actual = original.clone();
        match reason {
            0 => actual.tracks[0].locked = true,
            1 => {
                let duplicate = actual.tracks[0].clips[0].clone();
                actual.tracks[1].clips.push(duplicate);
            }
            2 => actual.tracks[0].clips[0].transform.opacity.keyframes[1].time = Time::ZERO,
            3 => actual.tracks[0].clips[0].transform.opacity.keyframes[1].value = f32::NAN,
            4 => {
                actual.tracks[0].clips[0].source = ClipSource::Media {
                    media: ct_model::MediaId(1),
                    video_stream: None,
                    audio_stream: Some(0),
                }
            }
            _ => unreachable!(),
        }
        let before = serde_json::to_vec(&actual).unwrap();
        assert!(set(&mut actual, id, Time::ZERO, TransitionEasing::Linear).is_err());
        assert_eq!(serde_json::to_vec(&actual).unwrap(), before);
    }
}
