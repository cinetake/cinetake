//! Draws the travelled portion of an outline. Progress measures arc length, so
//! circles and arrow heads draw at the same speed as their shafts.

use ct_model::annotation::{Annotation, AnnotationKind, LineEnd, ShapeKind};
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Transform};

pub fn draw(pixmap: &mut Pixmap, a: &Annotation, progress: f32, transform: Transform) {
    if a.freehand.as_ref().is_some_and(|p| !p.valid()) || !progress.is_finite() {
        return;
    }
    let Some(stroke) = a.style.stroke.filter(|stroke| stroke.width > 0.0) else {
        return;
    };
    if progress <= 0.0 {
        return;
    }
    let paths = paths(a, stroke.width);
    let length = |p: &[[f32; 2]]| p.windows(2).map(|w| distance(w[0], w[1])).sum::<f32>();
    let total: f32 = paths.iter().map(|p| length(p)).sum();
    if total <= f32::EPSILON && a.freehand.is_some() {
        if let Some(first) = paths.first().and_then(|p| p.first())
            && let Some(dot) = PathBuilder::from_circle(first[0], first[1], stroke.width * 0.5)
        {
            let mut paint = Paint::default();
            paint.set_color_rgba8(
                stroke.color[0],
                stroke.color[1],
                stroke.color[2],
                stroke.color[3],
            );
            pixmap.fill_path(&dot, &paint, FillRule::Winding, transform, None);
        }
        return;
    }
    let mut remaining = total * progress.clamp(0.0, 1.0);
    let mut path = PathBuilder::new();
    for points in paths {
        if remaining <= 0.0 {
            break;
        }
        let Some(first) = points.first() else {
            continue;
        };
        path.move_to(first[0], first[1]);
        for pair in points.windows(2) {
            let length = distance(pair[0], pair[1]);
            if length <= f32::EPSILON {
                continue;
            }
            let fraction = (remaining / length).min(1.0);
            path.line_to(
                pair[0][0] + (pair[1][0] - pair[0][0]) * fraction,
                pair[0][1] + (pair[1][1] - pair[0][1]) * fraction,
            );
            remaining -= length;
            if remaining <= 0.0 {
                break;
            }
        }
    }
    let Some(path) = path.finish() else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color_rgba8(
        stroke.color[0],
        stroke.color[1],
        stroke.color[2],
        stroke.color[3],
    );
    pixmap.stroke_path(
        &path,
        &paint,
        &tiny_skia::Stroke {
            width: stroke.width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            dash: stroke
                .dashed
                .then(|| {
                    let length = (stroke.width * 2.5).max(4.0);
                    tiny_skia::StrokeDash::new(vec![length, length * 0.7], 0.0)
                })
                .flatten(),
            ..Default::default()
        },
        transform,
        None,
    );
}

fn distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

fn paths(a: &Annotation, stroke: f32) -> Vec<Vec<[f32; 2]>> {
    let [w, h] = a.size;
    if let Some(path) = &a.freehand {
        return vec![path.points.iter().map(|p| [p[0] * w, p[1] * h]).collect()];
    }
    match a.kind {
        AnnotationKind::Shape(ShapeKind::Ellipse) => vec![
            (0..=256)
                .map(|i| {
                    let angle =
                        i as f32 / 256.0 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                    [w * 0.5 * (1.0 + angle.cos()), h * 0.5 * (1.0 + angle.sin())]
                })
                .collect(),
        ],
        AnnotationKind::Line { start, end } => {
            let mut lines = vec![vec![[0.0, h * 0.5], [w, h * 0.5]]];
            let head = (stroke * 3.0).max(12.0).min(w * 0.5);
            let half = (stroke * 1.6).max(7.0).min(h * 0.5);
            for (kind, x, dir) in [(start, 0.0, 1.0), (end, w, -1.0)] {
                if kind == LineEnd::Arrow {
                    lines.push(vec![
                        [x + dir * head, h * 0.5 - half],
                        [x, h * 0.5],
                        [x + dir * head, h * 0.5 + half],
                    ]);
                } else if kind == LineEnd::Dot {
                    let r = (stroke * 1.4).max(5.0).min(h * 0.5);
                    lines.push(
                        (0..=64)
                            .map(|i| {
                                let angle = i as f32 / 64.0 * std::f32::consts::TAU;
                                [x + dir * r + r * angle.cos(), h * 0.5 + r * angle.sin()]
                            })
                            .collect(),
                    );
                }
            }
            lines
        }
        _ => vec![vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h], [0.0, 0.0]]],
    }
}
