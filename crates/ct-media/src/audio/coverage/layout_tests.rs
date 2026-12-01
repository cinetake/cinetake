//! Only successfully accepted nonempty frames may change native-layout evidence.

use super::*;

fn at(frame: i64) -> Time {
    Time::from_samples(frame, 48_000)
}

#[test]
fn layout_evidence_is_conservative_across_all_native_frames() {
    let mut coverage = Coverage::new(Rational(1, 48_000), 0, 48_000);
    for (index, standard) in [true, true, false, true].into_iter().enumerate() {
        let start = index as i64 * 48;
        coverage
            .input(Some(start), None, at(start), 48_000, 48, standard)
            .unwrap();
        coverage.output(at(start), at(start + 48), 48).unwrap();
        assert_eq!(coverage.snapshot().unwrap().mono_stereo_only, index < 2);
    }
}

#[test]
fn rejected_or_empty_frame_does_not_poison_layout_evidence() {
    let mut coverage = Coverage::new(Rational(1, 48_000), 0, 48_000);
    coverage
        .input(Some(0), None, at(0), 48_000, 48, true)
        .unwrap();
    coverage.output(at(0), at(48), 48).unwrap();
    coverage.input(None, None, Time::MAX, 0, 0, false).unwrap();
    assert!(
        coverage
            .input(Some(49), None, at(49), 48_000, 48, false)
            .is_err()
    );
    assert!(coverage.snapshot().unwrap().mono_stereo_only);
    coverage
        .input(Some(48), None, at(48), 48_000, 48, true)
        .unwrap();
    coverage.output(at(48), at(96), 48).unwrap();
    assert!(coverage.snapshot().unwrap().mono_stereo_only);
}
