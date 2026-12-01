//! Stored Line metadata is observed without validating freehand geometry or write eligibility.
use super::*;
use ct_model::{
    Annotation, Time,
    annotation::{FreehandStroke, ShapeKind},
};
use serde_json::json;

#[test]
fn line_ends_raw_read_distinguishes_nonline_and_presence_of_even_malformed_freehand() {
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(1000),
        ClipSource::Color([255; 4]),
        Time::ZERO,
        None,
    );
    assert_eq!(inspect(&clip), AnnotationLineEnds::None {});
    clip.source =
        ClipSource::Annotation(Box::new(Annotation::shape(ShapeKind::Rectangle, [255; 4])));
    assert_eq!(inspect(&clip), AnnotationLineEnds::None {});
    clip.source = ClipSource::Annotation(Box::new(Annotation::arrow([255; 4])));
    assert_eq!(
        serde_json::to_value(inspect(&clip)).unwrap(),
        json!({"state":"stored","start":"none","end":"arrow","freehand":false})
    );
    let ClipSource::Annotation(a) = &mut clip.source else {
        unreachable!()
    };
    a.kind = AnnotationKind::Line {
        start: LineEnd::Dot,
        end: LineEnd::None,
    };
    a.freehand = Some(Box::new(FreehandStroke { points: vec![] }));
    let before = clip.clone();
    assert_eq!(
        serde_json::to_value(inspect(&clip)).unwrap(),
        json!({"state":"stored","start":"dot","end":"none","freehand":true})
    );
    assert_eq!(clip, before);
}
