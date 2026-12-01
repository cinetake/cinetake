use super::*;
use ct_model::{
    Clip, ClipSource, Easing, Keyframe,
    behavior::{Behavior, BehaviorKind, BehaviorPhase},
};

#[test]
fn behavior_parameters_update_exact_existing_row_with_bounds_without_progress_or_count_policy() {
    let mut original = Timeline::with_tracks(2);
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([1, 2, 3, 255]),
        Time(17),
        None,
    );
    let mut behavior = Behavior::new(BehaviorKind::Shake, BehaviorPhase::Exit, clip.duration);
    behavior.amount = -0.0;
    behavior.cycles = 7.25;
    behavior.progress.value = -0.0;
    behavior.progress.keyframes = vec![
        Keyframe {
            time: Time(99),
            value: 0.875,
            easing: Easing::Hold,
        },
        Keyframe {
            time: Time(-13),
            value: -3.0,
            easing: Easing::EaseIn,
        },
        Keyframe {
            time: Time(-13),
            value: 4.0,
            easing: Easing::EaseOut,
        },
    ];
    clip.transform.behaviors = vec![behavior; 34];
    clip.transform.position.set_at(Time(7), [1.0, -2.0], true);
    clip.audio.volume.set_at(Time(11), 0.5, true);
    let id = original.insert_clip(0, clip).unwrap();
    for (amount, cycles) in [
        (0, 100_000),
        (1_000_000_000, 100_000_000),
        (333_333_333, 7_250_000),
    ] {
        let mut actual = original.clone();
        let mut expected = original.clone();
        let row = &mut expected.tracks[0].clips[0].transform.behaviors[33];
        if row.amount != amount as f32 / 1_000_000.0 {
            row.amount = amount as f32 / 1_000_000.0;
        }
        row.cycles = cycles as f32 / 1_000_000.0;
        set(&mut actual, id, 33, amount, cycles).unwrap();
        assert_eq!(
            actual, expected,
            "only the exact row's two numeric fields differ"
        );
        let before = actual.clone();
        set(&mut actual, id, 33, amount, cycles).unwrap();
        assert!(super::super::clip_behaviors::same(&actual, &before));
    }
    let mut equal = original.clone();
    set(&mut equal, id, 33, 0, 7_250_000).unwrap();
    assert!(super::super::clip_behaviors::same(&original, &equal));
    assert_eq!(
        equal.tracks[0].clips[0].transform.behaviors[33]
            .amount
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    let mut legacy = original.clone();
    let row = &mut legacy.tracks[0].clips[0].transform.behaviors[33];
    row.amount = f32::NAN;
    row.cycles = f32::INFINITY;
    row.progress.value = f32::from_bits(0x7fc00029);
    row.progress.keyframes[0].value = f32::NEG_INFINITY;
    let progress = row.progress.clone();
    set(&mut legacy, id, 33, 250_000, 1_000_000).unwrap();
    let row = &legacy.tracks[0].clips[0].transform.behaviors[33];
    assert_eq!((row.amount, row.cycles), (0.25, 1.0));
    assert_eq!(row.progress.value.to_bits(), progress.value.to_bits());
    for (old, new) in progress.keyframes.iter().zip(&row.progress.keyframes) {
        assert_eq!(
            (old.time, old.value.to_bits(), old.easing),
            (new.time, new.value.to_bits(), new.easing)
        );
    }
    for (amount, cycles) in [
        (1_000_000_001, 1_000_000),
        (u64::MAX, 1_000_000),
        (0, 99_999),
        (0, 100_000_001),
        (0, u64::MAX),
    ] {
        let mut actual = original.clone();
        assert!(set(&mut actual, id, 0, amount, cycles).is_err());
        assert_eq!(actual, original);
    }
    for index in [34, u64::MAX] {
        let mut actual = original.clone();
        assert_eq!(
            set(&mut actual, id, index, 0, 1_000_000),
            Err(EditError::NotFound)
        );
        assert_eq!(actual, original);
    }
    for missing in [ClipId(0), ClipId(u64::MAX)] {
        let mut actual = original.clone();
        assert_eq!(
            set(&mut actual, missing, 0, 0, 1_000_000),
            Err(EditError::NotFound)
        );
        assert_eq!(actual, original);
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
            _ => {
                actual.tracks[0].clips[0].source = ClipSource::Media {
                    media: ct_model::MediaId(7),
                    video_stream: None,
                    audio_stream: Some(0),
                }
            }
        }
        let before = actual.clone();
        assert!(set(&mut actual, id, 0, 0, 7_250_000).is_err());
        assert_eq!(actual, before);
    }
}
