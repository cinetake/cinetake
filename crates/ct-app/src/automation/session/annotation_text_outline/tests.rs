//! Distinguish target class/no text/no outline, preserving legacy stroke scalars.
use super::*;
use ct_model::{
    Annotation, Time,
    annotation::{LineEnd, ShapeKind, Stroke},
};
use serde_json::json;

#[test]
fn annotation_text_outline_read_keeps_absence_legacy_dashed_and_nonfinite_width_without_writes() {
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(1000),
        ClipSource::Color([255; 4]),
        Time::ZERO,
        None,
    );
    assert_eq!(inspect(&clip), AnnotationTextOutline::None {});
    clip.source = ClipSource::Annotation(Box::new(Annotation::shape(
        ShapeKind::Rectangle,
        [1, 2, 3, 4],
    )));
    assert_eq!(inspect(&clip), AnnotationTextOutline::None {});
    clip.source = ClipSource::Annotation(Box::new(Annotation::text("literal")));
    assert_eq!(
        serde_json::to_value(inspect(&clip)).unwrap(),
        json!({"state":"stored","outline":null})
    );
    for (width, expected) in [
        (-0.0, json!("-0")),
        (-2.0, json!("-2")),
        (f32::NAN, json!(null)),
        (f32::INFINITY, json!(null)),
    ] {
        let ClipSource::Annotation(a) = &mut clip.source else {
            unreachable!()
        };
        a.text.as_mut().unwrap().outline = Some(Stroke {
            color: [1, 2, 3, 0],
            width,
            dashed: true,
        });
        assert_eq!(
            serde_json::to_value(inspect(&clip)).unwrap(),
            json!({"state":"stored","outline":{"color":[1,2,3,0],"width":expected,"dashed":true}})
        );
        let ClipSource::Annotation(a) = &clip.source else {
            unreachable!()
        };
        assert_eq!(
            a.text.as_ref().unwrap().outline.unwrap().width.to_bits(),
            width.to_bits()
        );
    }
    let ClipSource::Annotation(a) = &mut clip.source else {
        unreachable!()
    };
    a.kind = AnnotationKind::Line {
        start: LineEnd::None,
        end: LineEnd::Arrow,
    };
    assert_eq!(inspect(&clip), AnnotationTextOutline::None {});
    let ClipSource::Annotation(a) = &mut clip.source else {
        unreachable!()
    };
    a.kind = AnnotationKind::Shape(ShapeKind::Rectangle);
    a.text.as_mut().unwrap().outline = Some(Stroke {
        color: [4, 5, 6, 255],
        width: 1.5,
        dashed: true,
    });
    let before = serde_json::to_vec(&clip).unwrap();
    let _ = inspect(&clip);
    assert_eq!(serde_json::to_vec(&clip).unwrap(), before);
}
