use super::*;
use ct_model::{Clip, ClipSource, animation::Easing};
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
    clip.audio.volume.set_at(Time(17), 0.25, true);
    let id = timeline.insert_clip(0, clip).unwrap();
    (timeline, id)
}
#[test]
fn opacity_key_edits_keep_easing_other_channels_and_exact_noop_then_promote_final_value() {
    let (mut timeline, id) = fixture();
    let original = timeline.clone();
    assert!(!upsert(&mut timeline, id, Time::ZERO, 0).unwrap());
    assert_eq!(
        timeline.tracks[0].clips[0].transform.opacity.keyframes[0]
            .value
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    assert!(!remove(&mut timeline, id, Time(1)).unwrap());
    assert_eq!(timeline, original);
    assert!(upsert(&mut timeline, id, Time::ZERO, 250000).unwrap());
    assert!(upsert(&mut timeline, id, Time::from_millis(1000), 500000).unwrap());
    let channel = &timeline.tracks[0].clips[0].transform.opacity;
    assert_eq!(
        channel
            .keyframes
            .iter()
            .map(|key| key.easing)
            .collect::<Vec<_>>(),
        vec![Easing::Linear, Easing::EaseInOut, Easing::Hold]
    );
    assert_eq!(channel.at(Time::from_millis(500)), 0.375);
    assert_eq!(channel.at(Time::from_millis(1500)), 0.75);
    assert!(remove(&mut timeline, id, Time::from_millis(1000)).unwrap());
    assert!(remove(&mut timeline, id, Time::ZERO).unwrap());
    assert!(remove(&mut timeline, id, Time::from_millis(2000)).unwrap());
    let mut expected = original;
    expected.tracks[0].clips[0].transform.opacity = Animatable::constant(1.0);
    assert_eq!(timeline, expected);
}
#[test]
fn opacity_key_bounds_identity_locks_curve_safety_and_new_key_budget_refuse_atomically() {
    let (original, id) = fixture();
    for reason in 0..7 {
        let mut timeline = original.clone();
        match reason {
            0 => timeline.tracks[0].locked = true,
            1 => {
                let duplicate = timeline.tracks[0].clips[0].clone();
                timeline.tracks[1].clips.push(duplicate);
            }
            2 => {
                timeline.tracks[0].clips[0].source = ClipSource::Media {
                    media: ct_model::MediaId(1),
                    video_stream: None,
                    audio_stream: Some(0),
                }
            }
            3 => timeline.tracks[0].clips[0].transform.opacity.keyframes[1].time = Time::ZERO,
            4 => timeline.tracks[0].clips[0]
                .transform
                .opacity
                .keyframes
                .reverse(),
            5 => timeline.tracks[0].clips[0].transform.opacity.keyframes[0].time = Time(-1),
            6 => timeline.tracks[0].clips[0].transform.opacity.keyframes[1].value = f32::INFINITY,
            _ => unreachable!(),
        }
        let before = serde_json::to_vec(&timeline).unwrap();
        assert!(upsert(&mut timeline, id, Time::ZERO, 0).is_err());
        assert!(remove(&mut timeline, id, Time(1)).is_err());
        assert_eq!(serde_json::to_vec(&timeline).unwrap(), before);
    }
    let mut timeline = original.clone();
    for time in [Time(-1), Time::from_millis(2000) + Time(1)] {
        assert!(upsert(&mut timeline, id, time, 1).is_err());
        assert!(remove(&mut timeline, id, time).is_err());
    }
    assert!(upsert(&mut timeline, id, Time::ZERO, 1000001).is_err());
    assert_eq!(timeline, original);
    let channel = &mut timeline.tracks[0].clips[0].transform.opacity;
    channel.keyframes.clear();
    for index in 0..65 {
        channel.set_at(Time(index), 0.5, true);
    }
    assert!(upsert(&mut timeline, id, Time(65), 0).is_err());
    assert!(upsert(&mut timeline, id, Time(64), 0).unwrap());
    assert!(remove(&mut timeline, id, Time(64)).unwrap());
    assert!(upsert(&mut timeline, id, Time(64), 0).is_err());
    assert!(remove(&mut timeline, id, Time(63)).unwrap());
    assert!(upsert(&mut timeline, id, Time(64), 0).unwrap());
}
