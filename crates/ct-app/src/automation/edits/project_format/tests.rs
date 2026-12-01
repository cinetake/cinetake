use super::*;
use ct_model::{Clip, ClipSource, FrameRate, Time, Timeline};
#[test]
fn project_format_reuses_draft_bounds_keeps_exact_rationals_and_changes_only_two_settings() {
    let mut original = Project::default();
    original.settings.background = [7, 19, 31, 0];
    original.timeline = Timeline::with_tracks(2);
    let mut clip = Clip::new(
        Time(19),
        Time::from_millis(2000),
        ClipSource::Color([1, 2, 3, 255]),
        Time(37),
        None,
    );
    clip.transform.position.set_at(Time(17), [3.0, -4.0], true);
    original.timeline.insert_clip(0, clip).unwrap();
    for (canvas, num, den) in [
        ([2, 2], 1, 1),
        ([8192, 4096], 240, 1),
        ([1234, 678], 60000, 2002),
        ([64, 48], 1000000, 1000000),
    ] {
        let mut actual = original.clone();
        set(&mut actual, canvas, num, den).unwrap();
        let mut expected = original.clone();
        expected.settings.canvas = canvas;
        expected.settings.frame_rate = FrameRate { num, den };
        assert_eq!(actual, expected);
        set(&mut actual, canvas, num, den).unwrap();
        assert_eq!(actual, expected);
        assert!(same(&actual, &expected));
    }
    for (canvas, num, den) in [
        ([0, 48], 30, 1),
        ([1, 48], 30, 1),
        ([8193, 48], 30, 1),
        ([8192, 8192], 30, 1),
        ([64, 48], 0, 1),
        ([64, 48], 30, 0),
        ([64, 48], 1, 2),
        ([64, 48], 241, 1),
        ([64, 48], 1000001, 1000001),
    ] {
        let mut actual = original.clone();
        assert!(set(&mut actual, canvas, num, den).is_err());
        assert_eq!(actual, original);
    }
    for track in 0..2 {
        let mut actual = original.clone();
        actual.timeline.tracks[track].locked = true;
        let before = actual.clone();
        assert_eq!(
            set(
                &mut actual,
                original.settings.canvas,
                original.settings.frame_rate.num,
                original.settings.frame_rate.den
            ),
            Err(EditError::Locked)
        );
        assert_eq!(actual, before);
    }
    let mut a = original.clone();
    set(&mut a, [64, 48], 60000, 2002).unwrap();
    let mut b = a.clone();
    b.settings.frame_rate = FrameRate {
        num: 30000,
        den: 1001,
    };
    assert!(
        !same(&a, &b),
        "equal numeric rates retain distinct saved fractions"
    );
    a.timeline.tracks[0].clips[0].audio.volume.value = f32::NAN;
    assert!(same(&a, &a.clone()));
}
