//! Independent nullable raw shadow fields, including kinds not admitted for edits.
use super::*;
use ct_model::{
    Annotation, Time,
    annotation::{EffectKind, Shadow},
};
use serde_json::json;

#[test]
fn annotation_shadow_raw_any_annotation_keeps_absence_color_and_each_nullable_legacy_component() {
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(1000),
        ClipSource::Color([255; 4]),
        Time::ZERO,
        None,
    );
    assert_eq!(inspect(&clip), AnnotationShadow::None {});
    clip.source = ClipSource::Annotation(Box::new(Annotation::effect(EffectKind::Blur)));
    assert_eq!(
        serde_json::to_value(inspect(&clip)).unwrap(),
        json!({"state":"stored","shadow":{"state":"none"}})
    );
    for (shadow, expected) in [
        (
            Shadow {
                color: [1, 2, 3, 0],
                offset: [-0.0, -500.0],
                blur: 1000.0,
            },
            json!({"state":"stored","shadow":{"state":"stored","color":[1,2,3,0],"offset":["-0","-500"],"blur":"1000"}}),
        ),
        (
            Shadow {
                color: [4, 5, 6, 0],
                offset: [f32::NAN, 20.0],
                blur: f32::INFINITY,
            },
            json!({"state":"stored","shadow":{"state":"stored","color":[4,5,6,0],"offset":[null,"20"],"blur":null}}),
        ),
        (
            Shadow {
                color: [7, 8, 9, 255],
                offset: [10.0, f32::NEG_INFINITY],
                blur: -0.0,
            },
            json!({"state":"stored","shadow":{"state":"stored","color":[7,8,9,255],"offset":["10",null],"blur":"-0"}}),
        ),
    ] {
        let ClipSource::Annotation(a) = &mut clip.source else {
            unreachable!()
        };
        a.style.shadow = Some(shadow);
        assert_eq!(serde_json::to_value(inspect(&clip)).unwrap(), expected);
    }
}
