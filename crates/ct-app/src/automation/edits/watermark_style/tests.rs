use super::*;
use ct_model::{
    Timeline,
    project::{Anchor, Watermark},
};
#[test]
fn watermark_style_bounds_existing_only_equal_zero_bits_and_complete_slot_preservation() {
    let mut original = Project::default();
    original.timeline = Timeline::with_tracks(2);
    original.settings.watermark = Some(Watermark {
        enabled: false,
        path: "unopened-watermark.bmp".into(),
        anchor: Anchor::TopRight,
        size: 0.1,
        opacity: -0.0,
        margin: -0.0,
    });
    let mut actual = original.clone();
    set(&mut actual, 200000, 0, 0).unwrap();
    let wm = actual.settings.watermark.as_ref().unwrap();
    assert_eq!(wm.opacity.to_bits(), (-0.0_f32).to_bits());
    assert_eq!(wm.margin.to_bits(), (-0.0_f32).to_bits());
    let mut expected = original.clone();
    expected.settings.watermark.as_mut().unwrap().size = 0.2;
    assert_eq!(actual, expected);
    assert!(same(&actual, &expected));
    for (size, opacity, margin) in [
        (20000, 0, 0),
        (600000, 1000000, 1000000),
        (200000, 500000, 500),
    ] {
        let mut actual = original.clone();
        set(&mut actual, size, opacity, margin).unwrap();
        let mut expected = original.clone();
        let wm = expected.settings.watermark.as_mut().unwrap();
        wm.size = size as f32 / 1000000.0;
        if opacity != 0 {
            wm.opacity = opacity as f32 / 1000000.0;
        }
        if margin != 0 {
            wm.margin = margin as f32 / 1000.0;
        }
        assert_eq!(actual, expected);
    }
    for (size, opacity, margin) in [
        (19999, 0, 0),
        (600001, 0, 0),
        (20000, 1000001, 0),
        (20000, 0, 1000001),
        (u64::MAX, 0, 0),
    ] {
        let mut actual = original.clone();
        assert!(set(&mut actual, size, opacity, margin).is_err());
        assert_eq!(actual, original);
    }
    for row in 0..2 {
        let mut actual = original.clone();
        actual.timeline.tracks[row].locked = true;
        let before = actual.clone();
        assert_eq!(set(&mut actual, 100000, 0, 0), Err(EditError::Locked));
        assert_eq!(actual, before);
    }
    let mut missing = original.clone();
    missing.settings.watermark = None;
    let before = missing.clone();
    assert_eq!(set(&mut missing, 100000, 0, 0), Err(EditError::NotFound));
    assert_eq!(missing, before);
    let mut a = original.clone();
    let mut b = a.clone();
    b.settings.watermark.as_mut().unwrap().opacity = 0.0;
    assert!(!same(&a, &b));
    a.timeline.tracks[0].volume = f32::NAN;
    assert!(same(&a, &a.clone()));
    let wm = a.settings.watermark.as_mut().unwrap();
    wm.size = f32::NAN;
    wm.opacity = f32::INFINITY;
    wm.margin = f32::NEG_INFINITY;
    set(&mut a, 200000, 500000, 1000).unwrap();
    assert_eq!(a.settings.watermark.as_ref().unwrap().margin, 1.0);
}
