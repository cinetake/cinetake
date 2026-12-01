//! Read stored TextBlock appearance even for malformed annotation kinds, without validation.
use super::*;
use ct_model::{
    Annotation, Time,
    annotation::{HAlign, LineEnd},
};
use serde_json::json;

#[test]
fn annotation_style_raw_read_bounds_font_and_keeps_nonfinite_size_and_nonshape_text_distinct() {
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(1000),
        ClipSource::Color([255; 4]),
        Time::ZERO,
        None,
    );
    assert_eq!(inspect(&clip), AnnotationTextStyle::None {});
    let mut annotation = Annotation::arrow([255; 4]);
    assert!(annotation.text.is_none());
    clip.source = ClipSource::Annotation(Box::new(annotation.clone()));
    assert_eq!(inspect(&clip), AnnotationTextStyle::None {});
    annotation.kind = ct_model::annotation::AnnotationKind::Line {
        start: LineEnd::None,
        end: LineEnd::Arrow,
    };
    let text = ct_model::annotation::TextBlock {
        font: "\u{754c}".repeat(342),
        size: -0.0,
        color: [1, 2, 3, 4],
        bold: true,
        italic: true,
        align: HAlign::Left,
        valign: VAlign::Top,
        ..Default::default()
    };
    annotation.text = Some(text);
    clip.source = ClipSource::Annotation(Box::new(annotation));
    assert_eq!(
        serde_json::to_value(inspect(&clip)).unwrap(),
        json!({"state":"stored","font":"\u{754c}".repeat(341),"font_truncated":true,"size":"-0","color":[1,2,3,4],"bold":true,"italic":true,"align":"left","valign":"top"})
    );
    let ClipSource::Annotation(annotation) = &mut clip.source else {
        unreachable!()
    };
    assert_eq!(annotation.text.as_ref().unwrap().font.len(), 1026);
    for size in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let ClipSource::Annotation(annotation) = &mut clip.source else {
            unreachable!()
        };
        let text = annotation.text.as_mut().unwrap();
        text.size = size;
        text.font = "raw\nfamily".into();
        let read = serde_json::to_value(inspect(&clip)).unwrap();
        assert_eq!(read["size"], json!(null));
        assert_eq!(read["font"], json!("raw\nfamily"));
        assert_eq!(read["font_truncated"], json!(false));
        assert_eq!(read["color"], json!([1, 2, 3, 4]));
    }
}
