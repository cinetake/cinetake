//! Rechecks only new sampled group/local combinations before layer composition.
use super::{SvgCommand, SvgShape};
use ct_model::lottie::LottieTransform;

pub(super) fn matrix_at(shape: &SvgShape, group: &LottieTransform, frame: f64) -> Option<[f64; 6]> {
    let matrix = group.matrix_at(frame)?;
    let [a, b, c, d, e, f] = matrix;
    let [g, h, i, j, k, l] = shape.transform;
    let combined = [
        a * g + c * h,
        b * g + d * h,
        a * i + c * j,
        b * i + d * j,
        a * k + c * l + e,
        b * k + d * l + f,
    ];
    // These are the existing SvgShape::validate local coefficient/point/stroke
    // limits. They are private to ct-model; do not widen global SVG/layer rules.
    const COMPONENT: f64 = 1_000_000.0;
    const TRANSFORMED: f64 = 10_000_000.0;
    if !combined.iter().all(|value| value.abs() <= COMPONENT) {
        return None;
    }
    let [a, b, c, d, e, f] = combined;
    if shape.stroke.is_some_and(|stroke| {
        let extent = stroke.width * stroke.miter_limit * (a.abs() + b.abs() + c.abs() + d.abs());
        !extent.is_finite() || extent > TRANSFORMED
    }) {
        return None;
    }
    let valid = |[x, y]: [f64; 2]| {
        x.abs() <= COMPONENT
            && y.abs() <= COMPONENT
            && (a * x + c * y + e).abs() <= TRANSFORMED
            && (b * x + d * y + f).abs() <= TRANSFORMED
    };
    for &command in &shape.path {
        let okay = match command {
            SvgCommand::Move(p) | SvgCommand::Line(p) => valid(p),
            SvgCommand::Quad(p, q) => valid(p) && valid(q),
            SvgCommand::Cubic(p, q, r) => valid(p) && valid(q) && valid(r),
            SvgCommand::Close => true,
        };
        if !okay {
            return None;
        }
    }
    Some(matrix)
}
