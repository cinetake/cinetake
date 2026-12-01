use ct_model::annotation::{
    Annotation, EffectKind, HAlign, LineEnd, Shadow, ShapeKind, Stroke, TextBlock, VAlign,
};

use super::*;

#[test]
fn freehand_round_dot_and_animated_path_use_the_same_stroke_style() {
    let mut dot = Annotation::freehand(vec![[0.5, 0.5]], [40.0, 40.0], RED, 10.0);
    let r = rasterize(&dot, 1.0).unwrap();
    assert_eq!(at(&r, 1.0, 20.0, 20.0), RED);
    assert_eq!(at(&r, 1.0, 26.0, 20.0)[3], 0);
    dot.freehand.as_mut().unwrap().points = vec![[0.1, 0.1], [0.1, 0.9], [0.9, 0.9]];
    dot.size = [100.0, 100.0];
    dot.sketch = Some(ct_model::sketch::Sketch::new(ct_model::Time::from_seconds(
        2.0,
    )));
    let half = rasterize_at(&dot, 1.0, ct_model::Time::from_seconds(1.0)).unwrap();
    assert_eq!(at(&half, 1.0, 10.0, 40.0), RED);
    assert_eq!(at(&half, 1.0, 50.0, 90.0)[3], 0);
    let full = rasterize_at(&dot, 1.0, ct_model::Time::from_seconds(2.0)).unwrap();
    assert_eq!(at(&full, 1.0, 50.0, 90.0), RED);
    dot.sketch = None;
    dot.style.stroke.as_mut().unwrap().color = [0, 255, 0, 255];
    let static_path = rasterize_at(&dot, 1.0, ct_model::Time::ZERO).unwrap();
    assert_eq!(at(&static_path, 1.0, 50.0, 90.0), [0, 255, 0, 255]);
}

#[test]
fn freehand_json_renders_the_recorded_turns_instead_of_a_straight_line() {
    use ct_model::{Clip, ClipSource, Project, Time};
    let mut p = Project::default();
    let mut a = Annotation::arrow(RED);
    a.kind = ct_model::annotation::AnnotationKind::Line {
        start: LineEnd::None,
        end: LineEnd::None,
    };
    a.size = [100.0; 2];
    a.style.stroke.as_mut().unwrap().width = 8.0;
    p.timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Annotation(Box::new(a)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let json = p.to_json(None).unwrap().replacen(
        "\"kind\":",
        "\"freehand\":{\"points\":[[0.1,0.1],[0.1,0.9],[0.9,0.9]]},\"kind\":",
        1,
    );
    let loaded = Project::from_json(&json, None).unwrap();
    let ClipSource::Annotation(a) = &loaded.timeline.tracks[0].clips[0].source else {
        panic!()
    };
    let r = rasterize(a, 1.0).unwrap();
    assert_eq!(
        at(&r, 1.0, 50.0, 20.0)[3],
        0,
        "untouched control pixels stay transparent"
    );
    assert_eq!(
        at(&r, 1.0, 10.0, 30.0),
        RED,
        "the recorded vertical leg is visible"
    );
    assert_eq!(
        at(&r, 1.0, 50.0, 90.0),
        RED,
        "the recorded corner continues horizontally"
    );
    assert_eq!(at(&r, 1.0, 50.0, 50.0)[3], 0, "no replacement centerline");
}

const RED: [u8; 4] = [255, 0, 0, 255];

/// Pixel at canvas position `(x, y)` inside the box (accounting for the margin).
fn at(r: &Raster, scale: f32, x: f32, y: f32) -> [u8; 4] {
    r.pixel(
        ((x + r.margin) * scale) as u32,
        ((y + r.margin) * scale) as u32,
    )
}

/// Bounding box of pixels with alpha > 128 in raster pixels: (x0, y0, x1, y1).
fn ink_bounds(r: &Raster) -> Option<(u32, u32, u32, u32)> {
    let mut b: Option<(u32, u32, u32, u32)> = None;
    for y in 0..r.height {
        for x in 0..r.width {
            if r.pixel(x, y)[3] > 128 {
                b = Some(match b {
                    None => (x, y, x, y),
                    Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
                });
            }
        }
    }
    b
}

#[test]
fn rectangle_fills_the_box() {
    let a = Annotation::shape(ShapeKind::Rectangle, RED);
    let r = rasterize(&a, 1.0).unwrap();
    assert_eq!(r.margin, 2.0);
    assert_eq!((r.width, r.height), (604, 304));
    assert_eq!(at(&r, 1.0, 300.0, 150.0), RED);
    assert_eq!(at(&r, 1.0, 1.0, 1.0), RED);
    assert_eq!(r.pixel(0, 0)[3], 0, "margin stays transparent");
}

#[test]
fn scale_multiplies_the_resolution() {
    let a = Annotation::shape(ShapeKind::Ellipse, RED);
    let r = rasterize(&a, 2.0).unwrap();
    assert_eq!((r.width, r.height), (1208, 608));
    assert_eq!(at(&r, 2.0, 300.0, 150.0), RED);
    assert_eq!(at(&r, 2.0, 10.0, 10.0)[3], 0, "ellipse corners are empty");
}

#[test]
fn stroke_and_rounded_corners() {
    let mut a = Annotation::shape(ShapeKind::RoundedRectangle, [0, 0, 0, 0]);
    a.style.corner_radius = 40.0;
    a.style.stroke = Some(Stroke {
        color: [0, 0, 255, 255],
        width: 10.0,
        dashed: false,
    });
    let r = rasterize(&a, 1.0).unwrap();
    assert_eq!(r.margin, 7.0);
    assert_eq!(
        at(&r, 1.0, 300.0, 0.0),
        [0, 0, 255, 255],
        "top edge is stroked"
    );
    assert_eq!(at(&r, 1.0, 300.0, 150.0)[3], 0, "no fill");
    assert_eq!(at(&r, 1.0, 2.0, 2.0)[3], 0, "the corner is rounded off");
}

#[test]
fn arrow_points_right() {
    let a = Annotation::arrow(RED);
    let r = rasterize(&a, 1.0).unwrap();
    let mid = a.size[1] / 2.0;
    assert_eq!(at(&r, 1.0, 100.0, mid), RED, "shaft");
    assert_eq!(at(&r, 1.0, 100.0, mid - 15.0)[3], 0, "shaft is 12 px thick");
    // The head is wider than the shaft near the tip side.
    assert_eq!(at(&r, 1.0, 470.0, mid - 12.0), RED, "arrow head");
    assert_eq!(at(&r, 1.0, 30.0, mid - 12.0)[3], 0, "no head at the start");
    let mut both = a.clone();
    if let ct_model::annotation::AnnotationKind::Line { start, .. } = &mut both.kind {
        *start = LineEnd::Dot;
    }
    let r = rasterize(&both, 1.0).unwrap();
    assert_eq!(at(&r, 1.0, 17.0, mid - 12.0), RED, "dot at the start");
}

#[test]
fn huge_rasters_stay_within_the_pixel_budget() {
    let mut a = Annotation::shape(ShapeKind::Rectangle, RED);
    a.size = [16384.0, 16384.0];
    let r = rasterize(&a, 0.5).unwrap();
    // Each edge may round up by one pixel.
    let area = (r.width - 1) as u64 * (r.height - 1) as u64;
    assert!(
        area <= MAX_PIXELS as u64,
        "{} x {} raster",
        r.width,
        r.height
    );
    assert_eq!(r.width, r.height);
    assert!(
        r.width >= 4000,
        "not lowered further than needed: {}",
        r.width
    );
    let scale = raster_scale(&a, 0.5);
    assert_eq!(at(&r, scale, 8192.0, 8192.0), RED, "the whole box is drawn");
    assert_eq!(at(&r, scale, 16370.0, 16370.0), RED);
}

#[test]
fn raster_scale_limits_large_requests() {
    let mut a = Annotation::shape(ShapeKind::Rectangle, RED);
    assert_eq!(raster_scale(&a, 1.5), 1.5, "small rasters keep the scale");
    a.size = [1920.0, 1080.0];
    let limited = raster_scale(&a, 8.0);
    assert!(limited < 3.0, "a full-HD box at 8x is limited: {limited}");
    assert_eq!(
        raster_scale(&a, 6.0),
        limited,
        "requests beyond the limit give the same raster"
    );
    let r = rasterize(&a, 8.0).unwrap();
    assert_eq!(r.width, ((1920.0 + 2.0 * r.margin) * limited).ceil() as u32);
    // Long thin boxes are limited by the edge length instead.
    a.size = [100_000.0, 10.0];
    let thin = rasterize(&a, 1.0).unwrap();
    assert!(thin.width <= MAX_EDGE as u32, "{}", thin.width);
}

#[test]
fn effects_are_not_drawn() {
    assert!(rasterize(&Annotation::effect(EffectKind::Blur), 1.0).is_none());
}

#[test]
fn shadow_falls_down_right() {
    let mut a = Annotation::shape(ShapeKind::Rectangle, RED);
    a.size = [200.0, 100.0];
    a.style.shadow = Some(Shadow {
        color: [0, 0, 0, 255],
        offset: [10.0, 10.0],
        blur: 0.0,
    });
    let r = rasterize(&a, 1.0).unwrap();
    assert_eq!(r.margin, 12.0);
    assert_eq!(
        at(&r, 1.0, 205.0, 105.0),
        [0, 0, 0, 255],
        "shadow below right"
    );
    assert_eq!(at(&r, 1.0, -5.0, -5.0)[3], 0, "nothing above left");
    assert_eq!(at(&r, 1.0, 100.0, 50.0), RED, "shape stays on top");
}

fn text_box(text: &str, align: HAlign, valign: VAlign) -> Annotation {
    Annotation {
        text: Some(TextBlock {
            text: text.into(),
            size: 40.0,
            padding: 10.0,
            align,
            valign,
            color: [255, 255, 255, 255],
            ..TextBlock::default()
        }),
        size: [600.0, 200.0],
        ..Annotation::text("")
    }
}

#[test]
fn text_is_drawn_and_aligned() {
    let left = rasterize(&text_box("Hello", HAlign::Left, VAlign::Top), 1.0).unwrap();
    let (x0, y0, x1, y1) = ink_bounds(&left).expect("glyphs are drawn");
    let m = left.margin as u32;
    assert!(
        (m + 10..m + 20).contains(&x0),
        "left aligned at the padding: {x0}"
    );
    assert!((m + 10..m + 30).contains(&y0), "top aligned: {y0}");
    assert!(x1 - x0 > 60 && y1 - y0 > 20, "a word of 40 px text");

    let right = rasterize(&text_box("Hello", HAlign::Right, VAlign::Bottom), 1.0).unwrap();
    let (_, _, rx1, ry1) = ink_bounds(&right).unwrap();
    assert!((m + 575..=m + 590).contains(&rx1), "right aligned: {rx1}");
    assert!((m + 160..=m + 190).contains(&ry1), "bottom aligned: {ry1}");

    let center = rasterize(&text_box("Hello", HAlign::Center, VAlign::Middle), 1.0).unwrap();
    let (cx0, _, cx1, _) = ink_bounds(&center).unwrap();
    let mid = (cx0 + cx1) / 2;
    assert!(mid.abs_diff(m + 300) < 6, "centred: {mid}");
}

#[test]
fn text_wraps_and_supports_cyrillic_and_cjk() {
    let long = rasterize(
        &text_box(
            "Съешь же ещё этих мягких французских булок",
            HAlign::Left,
            VAlign::Top,
        ),
        1.0,
    )
    .unwrap();
    let (_, y0, _, y1) = ink_bounds(&long).expect("Cyrillic glyphs");
    assert!(y1 - y0 > 70, "wrapped onto several lines: {}", y1 - y0);
    let cjk = rasterize(
        &text_box("日本語 한국어 中文", HAlign::Left, VAlign::Top),
        1.0,
    )
    .unwrap();
    assert!(ink_bounds(&cjk).is_some(), "CJK glyphs via font fallback");
    let unknown = Annotation {
        text: Some(TextBlock {
            font: "No Such Font Family".into(),
            ..text_box("Fallback", HAlign::Left, VAlign::Top)
                .text
                .unwrap()
        }),
        ..text_box("", HAlign::Left, VAlign::Top)
    };
    assert!(ink_bounds(&rasterize(&unknown, 1.0).unwrap()).is_some());
}

#[test]
fn glyph_images_are_not_kept_between_draws() {
    // Font sizes and scales vary continuously (dragging the size field, thumbnails), so
    // glyph images kept per exact size would add up without bound.
    let mut a = text_box("Hello world", HAlign::Left, VAlign::Top);
    for size in [40.0, 40.5, 41.0] {
        a.text.as_mut().unwrap().size = size;
        assert!(ink_bounds(&rasterize(&a, 1.0).unwrap()).is_some());
    }
    let kept = crate::fonts::with_fonts(|fonts| fonts.rasterizer.image_cache.len());
    assert_eq!(kept, 0, "glyph images left in the shared cache");
}

#[test]
fn text_outline_surrounds_the_glyphs() {
    let mut a = text_box("I", HAlign::Center, VAlign::Middle);
    a.text.as_mut().unwrap().outline = Some(Stroke {
        color: [0, 0, 0, 255],
        width: 6.0,
        dashed: false,
    });
    let plain = rasterize(&text_box("I", HAlign::Center, VAlign::Middle), 1.0).unwrap();
    let outlined = rasterize(&a, 1.0).unwrap();
    // Margins differ, so compare ink widths.
    let (px0, _, px1, _) = ink_bounds(&plain).unwrap();
    let (ox0, _, ox1, _) = ink_bounds(&outlined).unwrap();
    assert!(
        (ox1 - ox0) >= (px1 - px0) + 10,
        "outline adds ~6 px per side: {} vs {}",
        ox1 - ox0,
        px1 - px0
    );
}
