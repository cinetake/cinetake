//! Convert endpoint arcs before the existing path simplifier sees them. Its
//! dependency buffers complete arcs, uses a tiny-radius line approximation,
//! and emits a zero-length line for coincident endpoints. Those cases need
//! explicit bounds and SVG path semantics here.
use std::fmt::Write;

use super::{MAX_SVG_COMMANDS, PathParser, PathSegment, Result, bounded};

/// Leaves ordinary commands to svgtypes, preserving relative and smooth syntax.
/// Generated cubics use absolute coordinates and exact authored endpoints.
pub(super) fn normalize(data: &str) -> Result<String> {
    use PathSegment as P;
    let mut output = String::new();
    let mut current = [0.0; 2];
    let mut origin = current;
    let mut previous_arc = false;
    let mut count = 0;
    for segment in PathParser::from(data) {
        let segment = segment.map_err(|_| "Invalid SVG path")?;
        let relative = !segment.is_abs();
        let end = match segment {
            P::MoveTo { x, y, .. }
            | P::LineTo { x, y, .. }
            | P::CurveTo { x, y, .. }
            | P::SmoothCurveTo { x, y, .. }
            | P::Quadratic { x, y, .. }
            | P::SmoothQuadratic { x, y, .. }
            | P::EllipticalArc { x, y, .. } => [
                bounded(x + if relative { current[0] } else { 0.0 })?,
                bounded(y + if relative { current[1] } else { 0.0 })?,
            ],
            P::HorizontalLineTo { x, .. } => [
                bounded(x + if relative { current[0] } else { 0.0 })?,
                current[1],
            ],
            P::VerticalLineTo { y, .. } => [
                current[0],
                bounded(y + if relative { current[1] } else { 0.0 })?,
            ],
            P::ClosePath { .. } => origin,
        };
        let command = char::from(segment.command());
        match segment {
            P::EllipticalArc {
                rx,
                ry,
                x_axis_rotation,
                large_arc,
                sweep,
                ..
            } => {
                let curves = curves(current, end, [rx, ry], x_axis_rotation, large_arc, sweep)?;
                count += curves.len();
                check_count(count)?;
                for curve in curves {
                    match curve {
                        ArcPart::Line([x, y]) => write!(output, "L{x:e} {y:e} "),
                        ArcPart::Cubic([a, b], [c, d], [x, y]) => {
                            write!(output, "C{a:e} {b:e} {c:e} {d:e} {x:e} {y:e} ")
                        }
                    }
                    .expect("writing to a String cannot fail");
                }
            }
            _ => {
                count += 1;
                check_count(count)?;
                // An arc does not supply a reflected control point to S/T,
                // even when it was omitted or expanded into cubic commands.
                let control = if relative { [0.0; 2] } else { current };
                match segment {
                    P::MoveTo { x, y, .. } | P::LineTo { x, y, .. } => {
                        write!(output, "{command}{x:e} {y:e} ")
                    }
                    P::SmoothQuadratic { x, y, .. } if !previous_arc => {
                        write!(output, "{command}{x:e} {y:e} ")
                    }
                    P::HorizontalLineTo { x, .. } => write!(output, "{command}{x:e} "),
                    P::VerticalLineTo { y, .. } => write!(output, "{command}{y:e} "),
                    P::CurveTo {
                        x1,
                        y1,
                        x2,
                        y2,
                        x,
                        y,
                        ..
                    } => {
                        write!(output, "{command}{x1:e} {y1:e} {x2:e} {y2:e} {x:e} {y:e} ")
                    }
                    P::SmoothCurveTo { x2, y2, x, y, .. } if previous_arc => {
                        let c = if relative { 'c' } else { 'C' };
                        write!(
                            output,
                            "{c}{:e} {:e} {x2:e} {y2:e} {x:e} {y:e} ",
                            control[0], control[1]
                        )
                    }
                    P::SmoothCurveTo { x2, y2, x, y, .. } => {
                        write!(output, "{command}{x2:e} {y2:e} {x:e} {y:e} ")
                    }
                    P::Quadratic { x1, y1, x, y, .. } => {
                        write!(output, "{command}{x1:e} {y1:e} {x:e} {y:e} ")
                    }
                    P::SmoothQuadratic { x, y, .. } => {
                        let c = if relative { 'q' } else { 'Q' };
                        write!(output, "{c}{:e} {:e} {x:e} {y:e} ", control[0], control[1])
                    }
                    P::ClosePath { .. } => write!(output, "{command} "),
                    P::EllipticalArc { .. } => unreachable!("arc uses the outer arm"),
                }
                .expect("writing to a String cannot fail");
            }
        }
        if matches!(segment, P::MoveTo { .. }) {
            origin = end;
        }
        current = end;
        previous_arc = matches!(segment, P::EllipticalArc { .. });
    }
    Ok(output)
}

fn check_count(count: usize) -> Result<()> {
    if count > MAX_SVG_COMMANDS {
        Err("SVG path has too many commands after arc expansion".into())
    } else {
        Ok(())
    }
}

enum ArcPart {
    Line([f64; 2]),
    Cubic([f64; 2], [f64; 2], [f64; 2]),
}

fn curves(
    from: [f64; 2],
    to: [f64; 2],
    radii: [f64; 2],
    rotation: f64,
    large: bool,
    sweep: bool,
) -> Result<Vec<ArcPart>> {
    use std::f64::consts::TAU;
    if from == to {
        return Ok(Vec::new());
    }
    let [mut rx, mut ry] = radii.map(f64::abs);
    if rx == 0.0 || ry == 0.0 {
        return Ok(vec![ArcPart::Line(to)]);
    }
    let (sin, cos) = rotation.rem_euclid(360.0).to_radians().sin_cos();
    let dx = (from[0] - to[0]) * 0.5;
    let dy = (from[1] - to[1]) * 0.5;
    let x = cos * dx + sin * dy;
    let y = -sin * dx + cos * dy;
    // SVG endpoint-to-center conversion, with automatic enlargement of radii.
    // Evaluate corrected radii directly rather than multiplying by an infinite
    // scale when both authored radii are tiny but their ratio is ordinary.
    if (x / rx).hypot(y / ry) > 1.0 {
        let scaled_y = if y == 0.0 { 0.0 } else { y * (rx / ry) };
        let scaled_x = if x == 0.0 { 0.0 } else { x * (ry / rx) };
        rx = bounded(x.hypot(scaled_y))?;
        ry = bounded(y.hypot(scaled_x))?;
    }
    let nx = x / rx;
    let ny = y / ry;
    let norm = nx.hypot(ny);
    if !norm.is_finite() || norm == 0.0 {
        return Err("SVG arc cannot be resolved within numeric bounds".into());
    }
    let sign = if large == sweep { -1.0 } else { 1.0 };
    let height = (1.0 - norm * norm).max(0.0).sqrt() * sign;
    let cx = rx * (ny / norm) * height;
    let cy = -ry * (nx / norm) * height;
    let center = [
        cos * cx - sin * cy + (from[0] + to[0]) * 0.5,
        sin * cx + cos * cy + (from[1] + to[1]) * 0.5,
    ];
    let start = ((y - cy) / ry).atan2((x - cx) / rx);
    let finish = ((-y - cy) / ry).atan2((-x - cx) / rx);
    let mut angle = (finish - start) % TAU;
    if sweep && angle < 0.0 {
        angle += TAU;
    } else if !sweep && angle > 0.0 {
        angle -= TAU;
    }
    // Distinct but very close endpoints can have identical rounded angles.
    // The large-arc flag still requires the nearly complete ellipse.
    if angle == 0.0 && large {
        angle = if sweep { TAU } else { -TAU };
    }
    // Same subdivision estimate and local 0.1-unit tolerance as the existing
    // svgtypes/kurbo simplifier, but count and radii are bounded before allocation.
    let per_turn = (1.1163 * rx.max(ry) / 0.1).powf(1.0 / 6.0).max(3.999_999);
    let count = (per_turn * angle.abs() / TAU).ceil().max(1.0) as usize;
    if count > 16 || !angle.is_finite() {
        return Err("SVG arc exceeds the bounded curve subdivision".into());
    }
    let step = angle / count as f64;
    let arm = (4.0 / 3.0) * (step * 0.25).tan();
    let sample = |angle: f64| {
        let (s, c) = angle.sin_cos();
        (
            [
                center[0] + cos * rx * c - sin * ry * s,
                center[1] + sin * rx * c + cos * ry * s,
            ],
            [-cos * rx * s - sin * ry * c, -sin * rx * s + cos * ry * c],
        )
    };
    let checked = |p: [f64; 2]| -> Result<[f64; 2]> { Ok([bounded(p[0])?, bounded(p[1])?]) };
    let mut result = Vec::with_capacity(count);
    let mut point = from;
    for index in 0..count {
        let (_, tangent) = sample(start + step * index as f64);
        let (next, next_tangent) = sample(start + step * (index + 1) as f64);
        let end = if index + 1 == count { to } else { next };
        let first = checked([point[0] + arm * tangent[0], point[1] + arm * tangent[1]])?;
        let second = checked([
            end[0] - arm * next_tangent[0],
            end[1] - arm * next_tangent[1],
        ])?;
        result.push(ArcPart::Cubic(first, second, checked(end)?));
        point = end;
    }
    Ok(result)
}
