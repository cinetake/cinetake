//! Vector shapes, lines and arrow heads.

use ct_model::annotation::{Annotation, LineEnd, ShapeKind, Stroke};
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Rect, Transform};

fn paint(color: [u8; 4]) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(color[0], color[1], color[2], color[3]);
    paint.anti_alias = true;
    paint
}

fn skia_stroke(stroke: &Stroke, cap: LineCap) -> tiny_skia::Stroke {
    let dash = stroke.dashed.then(|| {
        let on = (stroke.width * 2.5).max(4.0);
        tiny_skia::StrokeDash::new(vec![on, on * 0.7], 0.0)
    });
    tiny_skia::Stroke {
        width: stroke.width.max(0.5),
        line_cap: cap,
        line_join: LineJoin::Round,
        dash: dash.flatten(),
        ..Default::default()
    }
}

/// Rounded rectangle; `r` is clamped to half the shorter side.
fn rounded_rect(path: &mut PathBuilder, x: f32, y: f32, w: f32, h: f32, r: f32) {
    let r = r.clamp(0.0, w.min(h) / 2.0);
    if r <= 0.0 {
        if let Some(rect) = Rect::from_xywh(x, y, w, h) {
            path.push_rect(rect);
        }
        return;
    }
    // Cubic approximation of a quarter circle.
    let k = r * 0.552_284_8;
    let (x1, y1) = (x + w, y + h);
    path.move_to(x + r, y);
    path.line_to(x1 - r, y);
    path.cubic_to(x1 - r + k, y, x1, y + r - k, x1, y + r);
    path.line_to(x1, y1 - r);
    path.cubic_to(x1, y1 - r + k, x1 - r + k, y1, x1 - r, y1);
    path.line_to(x + r, y1);
    path.cubic_to(x + r - k, y1, x, y1 - r + k, x, y1 - r);
    path.line_to(x, y + r);
    path.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    path.close();
}

fn shape_path(kind: ShapeKind, w: f32, h: f32, radius: f32) -> Option<Path> {
    let mut path = PathBuilder::new();
    match kind {
        ShapeKind::Rectangle => rounded_rect(&mut path, 0.0, 0.0, w, h, 0.0),
        ShapeKind::RoundedRectangle => rounded_rect(&mut path, 0.0, 0.0, w, h, radius),
        ShapeKind::Ellipse => path.push_oval(Rect::from_xywh(0.0, 0.0, w, h)?),
        ShapeKind::Triangle => {
            path.move_to(w / 2.0, 0.0);
            path.line_to(w, h);
            path.line_to(0.0, h);
            path.close();
        }
        ShapeKind::SpeechBubble => {
            // Body in the upper 80 %, tail pointing down at the lower left.
            let body = h * 0.8;
            let r = radius.clamp(0.0, w.min(body) / 2.0);
            let k = r * 0.552_284_8;
            let tail_left = (w * 0.18).max(r);
            let tail_right = tail_left + (w * 0.14).max(8.0);
            path.move_to(r, 0.0);
            path.line_to(w - r, 0.0);
            path.cubic_to(w - r + k, 0.0, w, r - k, w, r);
            path.line_to(w, body - r);
            path.cubic_to(w, body - r + k, w - r + k, body, w - r, body);
            path.line_to(tail_right, body);
            path.line_to(tail_left * 0.6, h);
            path.line_to(tail_left, body);
            path.line_to(r, body);
            path.cubic_to(r - k, body, 0.0, body - r + k, 0.0, body - r);
            path.line_to(0.0, r);
            path.cubic_to(0.0, r - k, r - k, 0.0, r, 0.0);
            path.close();
        }
    }
    path.finish()
}

pub fn draw_shape(pixmap: &mut Pixmap, kind: ShapeKind, a: &Annotation, transform: Transform) {
    let [w, h] = a.size;
    let Some(path) = shape_path(kind, w, h, a.style.corner_radius) else {
        return;
    };
    if let Some(fill) = a.style.fill
        && fill[3] > 0
    {
        pixmap.fill_path(&path, &paint(fill), FillRule::Winding, transform, None);
    }
    if let Some(stroke) = &a.style.stroke
        && stroke.width > 0.0
    {
        pixmap.stroke_path(
            &path,
            &paint(stroke.color),
            &skia_stroke(stroke, LineCap::Butt),
            transform,
            None,
        );
    }
}

pub fn draw_line(
    pixmap: &mut Pixmap,
    start: LineEnd,
    end: LineEnd,
    a: &Annotation,
    transform: Transform,
) {
    let Some(stroke) = a.style.stroke.filter(|s| s.width > 0.0) else {
        return;
    };
    let [w, h] = a.size;
    let y = h / 2.0;
    let head_len = (stroke.width * 3.0).max(12.0).min(w / 2.0);
    let head_half = (stroke.width * 1.6).max(7.0).min(h / 2.0);
    // Shorten the shaft under arrow heads so the butt end stays hidden.
    let inset = |e: LineEnd| match e {
        LineEnd::Arrow => head_len * 0.8,
        _ => 0.0,
    };
    let (x0, x1) = (inset(start), w - inset(end));
    let color = paint(stroke.color);
    if x1 > x0 {
        let mut shaft = PathBuilder::new();
        shaft.move_to(x0, y);
        shaft.line_to(x1, y);
        if let Some(path) = shaft.finish() {
            pixmap.stroke_path(
                &path,
                &color,
                &skia_stroke(&stroke, LineCap::Butt),
                transform,
                None,
            );
        }
    }
    for (e, tip, dir) in [(start, 0.0, 1.0), (end, w, -1.0)] {
        let mut head = PathBuilder::new();
        match e {
            LineEnd::None => continue,
            LineEnd::Arrow => {
                head.move_to(tip, y);
                head.line_to(tip + dir * head_len, y - head_half);
                head.line_to(tip + dir * head_len, y + head_half);
                head.close();
            }
            LineEnd::Dot => {
                let r = (stroke.width * 1.4).max(5.0).min(h / 2.0);
                head.push_circle(tip + dir * r, y, r);
            }
        }
        if let Some(path) = head.finish() {
            pixmap.fill_path(&path, &color, FillRule::Winding, transform, None);
        }
    }
}
