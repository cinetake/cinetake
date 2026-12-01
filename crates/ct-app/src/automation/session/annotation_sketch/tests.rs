//! Raw structural summary stays bounded and never normalizes legacy curves.
use super::*;
use ct_model::{Annotation, annotation::EffectKind};
use serde_json::json;

#[test]
fn annotation_sketch_structure_is_exact_bitwise_bounded_and_readable_for_all_annotations() {
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(1000),
        ClipSource::Color([255; 4]),
        Time::ZERO,
        None,
    );
    assert_eq!(inspect(&clip), AnnotationSketch::None {});
    clip.source = ClipSource::Annotation(Box::new(Annotation::effect(EffectKind::Blur)));
    assert_eq!(
        serde_json::to_value(inspect(&clip)).unwrap(),
        json!({"state":"stored","sketch":null})
    );
    for duration in [
        Time(1),
        Time::from_millis(50),
        Time::from_millis(60_000),
        Time(i64::MAX),
    ] {
        let ClipSource::Annotation(a) = &mut clip.source else {
            unreachable!()
        };
        let mut saved = Sketch::new(Time::from_millis(1000));
        // Raw legacy structure may have any positive final tick. The public
        // constructor intentionally clamps a requested sub-ms duration to 1ms.
        saved.progress.keyframes[1].time = duration;
        a.sketch = Some(saved);
        assert_eq!(
            serde_json::to_value(inspect(&clip)).unwrap(),
            json!({"state":"stored","sketch":{"state":"canonical","duration":duration.ticks().to_string()}})
        );
    }
    let canonical = Sketch::new(Time::from_millis(1000));
    for reason in 0..10 {
        let mut changed = canonical.clone();
        match reason {
            0 => changed.progress.value = -0.0,
            1 => changed.progress.keyframes[0].value = -0.0,
            2 => changed.progress.keyframes[1].value = f32::NAN,
            3 => changed.progress.keyframes[0].time = Time(1),
            4 => changed.progress.keyframes[1].time = Time::ZERO,
            5 => changed.progress.keyframes[1].time = Time(i64::MIN),
            6 => changed.progress.keyframes[0].easing = Easing::Hold,
            7 => changed.progress.keyframes[1].easing = Easing::EaseInOut,
            8 => changed.progress.keyframes.clear(),
            9 => changed
                .progress
                .keyframes
                .push(changed.progress.keyframes[1]),
            _ => unreachable!(),
        }
        let ClipSource::Annotation(a) = &mut clip.source else {
            unreachable!()
        };
        a.sketch = Some(changed);
        assert_eq!(
            inspect(&clip),
            AnnotationSketch::Stored {
                sketch: Some(AnnotationSketchCurve::Custom {})
            },
            "reason {reason}"
        );
    }
    let ClipSource::Annotation(a) = &mut clip.source else {
        unreachable!()
    };
    a.sketch = Some(canonical.clone());
    let before = serde_json::to_vec(&clip).unwrap();
    let summary = serde_json::to_vec(&inspect(&clip)).unwrap();
    assert!(summary.len() < 128);
    assert_eq!(serde_json::to_vec(&clip).unwrap(), before);
}
