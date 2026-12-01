use ct_model::annotation::{Annotation, HAlign, VAlign};

use super::{rasterize, rasterize_text_reveal};

fn text(value: &str) -> Annotation {
    let mut annotation = Annotation::text(value);
    annotation.size = [180.0, 170.0];
    annotation.style.fill = None;
    annotation.style.stroke = None;
    annotation.style.shadow = None;
    let block = annotation.text.as_mut().unwrap();
    block.size = 30.0;
    block.padding = 6.0;
    block.color = [255; 4];
    block.outline = None;
    block.valign = VAlign::Middle;
    annotation
}

#[test]
fn text_reveal_keeps_full_alignment_wrapping_and_complete_glyph_pixels() {
    let mut annotation = text("CINET A\u{301}B\r\nSecond line longer");
    for align in [HAlign::Left, HAlign::Center, HAlign::Right] {
        annotation.text.as_mut().unwrap().align = align;
        let full = rasterize(&annotation, 1.0).unwrap();
        let complete = rasterize_text_reveal(
            &annotation,
            1.0,
            annotation.text.as_ref().unwrap().text.len(),
        )
        .unwrap();
        assert_eq!(full.rgba, complete.rgba);
        let hidden = rasterize_text_reveal(&annotation, 1.0, 0).unwrap();
        assert!(hidden.rgba.iter().all(|byte| *byte == 0));
        let partial = rasterize_text_reveal(&annotation, 1.0, 1).unwrap();
        assert_eq!([partial.width, partial.height], [full.width, full.height]);
        let partial_pixels = partial.rgba.as_chunks::<4>().0;
        let complete_pixels = full.rgba.as_chunks::<4>().0;
        assert!(partial_pixels.iter().any(|pixel| pixel[3] != 0));
        assert_ne!(partial.rgba, full.rgba);
        for (visible, complete) in partial_pixels.iter().zip(complete_pixels) {
            assert!(visible[3] <= complete[3], "revealing must not move glyphs");
        }
    }
}

#[test]
fn text_reveal_respects_crlf_offsets_background_and_utf8_boundaries() {
    let mut annotation = text("A\r\nB");
    annotation.text.as_mut().unwrap().valign = VAlign::Top;
    annotation.style.fill = Some([13, 27, 51, 255]);
    let before_second = rasterize_text_reveal(&annotation, 1.0, 3).unwrap();
    let mut reference = annotation.clone();
    reference.text.as_mut().unwrap().text = "A\r\n ".into();
    assert_eq!(before_second.rgba, rasterize(&reference, 1.0).unwrap().rgba);
    let mut empty = annotation.clone();
    empty.text.as_mut().unwrap().text.clear();
    assert_eq!(
        rasterize_text_reveal(&annotation, 1.0, 0).unwrap().rgba,
        rasterize(&empty, 1.0).unwrap().rgba
    );
    assert!(rasterize_text_reveal(&annotation, 1.0, 5).is_none());
    let combined = text("A\u{301}B");
    assert!(rasterize_text_reveal(&combined, 1.0, 2).is_none());
}
