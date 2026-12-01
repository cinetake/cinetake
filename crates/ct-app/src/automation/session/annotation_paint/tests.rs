//! Raw stored style is distinct from mutation permission and model validity.
use super::*;
use ct_model::{
    Annotation, Time,
    annotation::{EffectKind, Stroke},
};
use serde_json::json;

#[test]
fn annotation_paint_raw_any_annotation_retains_none_alpha_zero_and_nullable_legacy_width() {
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(1000),
        ClipSource::Color([255; 4]),
        Time::ZERO,
        None,
    );
    assert_eq!(inspect(&clip), AnnotationPaint::None {});
    let mut a = Annotation::effect(EffectKind::Blur);
    a.style.fill = None;
    a.style.stroke = None;
    clip.source = ClipSource::Annotation(Box::new(a));
    assert_eq!(
        serde_json::to_value(inspect(&clip)).unwrap(),
        json!({"state":"stored","fill":null,"stroke":{"state":"none"}})
    );
    for (width, spelling) in [(-0.0, "-0"), (-2.0, "-2"), (1.25, "1.25"), (1000.0, "1000")] {
        let ClipSource::Annotation(a) = &mut clip.source else {
            unreachable!()
        };
        a.style.fill = Some([1, 2, 3, 0]);
        a.style.stroke = Some(Stroke {
            color: [4, 5, 6, 0],
            width,
            dashed: true,
        });
        assert_eq!(
            serde_json::to_value(inspect(&clip)).unwrap(),
            json!({"state":"stored","fill":[1,2,3,0],"stroke":{"state":"stored","color":[4,5,6,0],"width":spelling,"dashed":true}})
        );
        let ClipSource::Annotation(a) = &clip.source else {
            unreachable!()
        };
        assert_eq!(a.style.stroke.unwrap().width.to_bits(), width.to_bits());
    }
    for width in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let ClipSource::Annotation(a) = &mut clip.source else {
            unreachable!()
        };
        a.style.stroke.as_mut().unwrap().width = width;
        assert_eq!(
            serde_json::to_value(inspect(&clip)).unwrap(),
            json!({"state":"stored","fill":[1,2,3,0],"stroke":{"state":"stored","color":[4,5,6,0],"width":null,"dashed":true}})
        );
    }
}
