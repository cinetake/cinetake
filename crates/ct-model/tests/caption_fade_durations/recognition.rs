use super::*;

#[test]
fn literal_canonical_curves_recover_exact_durations_without_changing_bytes() {
    for (duration, entry, exit, keys) in [
        (
            101,
            37,
            19,
            vec![(0, 0.0), (37, 1.0), (82, 1.0), (101, 0.0)],
        ),
        (10, 4, 6, vec![(0, 0.0), (4, 1.0), (10, 0.0)]),
        (10, 0, 3, vec![(0, 1.0), (7, 1.0), (10, 0.0)]),
        (10, 4, 0, vec![(0, 0.0), (4, 1.0), (10, 1.0)]),
        (10, 0, 0, vec![]),
        (1, 0, 1, vec![(0, 1.0), (1, 0.0)]),
        (1, 1, 0, vec![(0, 0.0), (1, 1.0)]),
        (1, 0, 0, vec![]),
        (
            i64::MAX,
            i64::MAX - 1,
            1,
            vec![(0, 0.0), (i64::MAX - 1, 1.0), (i64::MAX, 0.0)],
        ),
    ] {
        let fade = curve(&keys);
        let before = serde_json::to_vec(&fade).unwrap();
        assert_eq!(
            fade.durations(Time(duration)),
            Some((Time(entry), Time(exit)))
        );
        assert_eq!(serde_json::to_vec(&fade).unwrap(), before);
    }
    assert_eq!(
        CaptionFade::preset(Time(7)).durations(Time(7)),
        Some((Time(3), Time(3)))
    );
}

#[test]
fn recognition_requires_every_key_base_value_and_easing_to_be_canonical() {
    let original = curve(&[(0, 0.0), (37, 1.0), (82, 1.0), (101, 0.0)]);
    let mut custom = Vec::new();
    let mut changed = original.clone();
    changed.opacity.value = 0.75;
    custom.push(changed);
    for index in 0..4 {
        let mut changed = original.clone();
        changed.opacity.keyframes[index].value = 0.5;
        custom.push(changed);
        let mut changed = original.clone();
        changed.opacity.keyframes[index].easing = Easing::Hold;
        custom.push(changed);
    }
    let mut negative_zero = original.clone();
    negative_zero.opacity.keyframes[0].value = -0.0;
    custom.push(negative_zero);
    custom.push(curve(&[(1, 0.0), (37, 1.0), (82, 1.0), (101, 0.0)]));
    custom.push(curve(&[(0, 0.0), (37, 1.0), (82, 1.0), (102, 0.0)]));
    custom.push(curve(&[(0, 0.0), (37, 1.0), (37, 1.0), (101, 0.0)]));
    custom.push(curve(&[(0, 0.0), (82, 1.0), (37, 1.0), (101, 0.0)]));
    custom.push(curve(&[(0, 1.0)]));
    // No unchecked subtraction of an outside penultimate key from MAX.
    custom.push(curve(&[(i64::MIN, 1.0), (101, 0.0)]));
    for (index, fade) in custom.iter().enumerate() {
        let before = serde_json::to_vec(fade).unwrap();
        assert_eq!(
            fade.durations(Time(101)),
            None,
            "accepted custom curve {index}"
        );
        assert_eq!(
            fade.durations(Time::MAX),
            None,
            "accepted extreme curve {index}"
        );
        assert_eq!(serde_json::to_vec(fade).unwrap(), before);
    }
    for duration in [0, -1, i64::MIN] {
        assert!(curve(&[]).durations(Time(duration)).is_none());
    }
    for base in [f32::NAN, f32::INFINITY, 0.5] {
        let fade = CaptionFade {
            opacity: Animatable::constant(base),
        };
        assert!(fade.durations(Time(101)).is_none());
    }
}

#[test]
fn preserved_edit_curves_are_custom_even_if_interior_samples_match() {
    let canonical = curve(&[(0, 0.0), (37, 1.0), (82, 1.0), (101, 0.0)]);
    let mut split = canonical.clone();
    split.split_at(Time(50));
    let mut shifted = canonical.clone();
    shifted.shift(Time(-10));
    let mut outside = canonical.clone();
    outside.split_at(Time(-1));
    let held = canonical.held_at(Time(20));
    for edited in [split, shifted, outside, held] {
        edited.validate().unwrap();
        let before = serde_json::to_vec(&edited).unwrap();
        assert!(edited.durations(Time(101)).is_none());
        assert_eq!(serde_json::to_vec(&edited).unwrap(), before);
    }
    // A redundant extra key is custom even without a changed sampled phase.
    let mut redundant = canonical.clone();
    redundant.split_at(Time(50));
    for t in 0..=101 {
        near(redundant.opacity_at(Time(t)), canonical.opacity_at(Time(t)));
    }
    assert!(redundant.durations(Time(101)).is_none());
}
