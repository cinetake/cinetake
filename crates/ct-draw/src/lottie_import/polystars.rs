//! Static, unrounded radial geometry only; no morphing or count rounding.
use super::{Object, Result, SvgCommand, allowed, integer, required, scalar, static_value, vector};

fn scalar_field(object: &Object, key: &str, bound: f64) -> Result<f64> {
    scalar(static_value(required(object, key)?)?, bound)
}

struct Geometry {
    points: usize,
    position: [f64; 2],
    rotation: f64,
    outer: f64,
    inner: Option<f64>,
    reversed: bool,
}

fn read(object: &Object) -> Result<Geometry> {
    allowed(
        object,
        &[
            "ty", "nm", "mn", "ix", "hd", "d", "sy", "pt", "p", "r", "or", "os", "ir", "is",
        ],
    )?;
    let direction = integer(required(object, "d")?, 1, 3)?;
    if direction != 1 && direction != 3 {
        return Err("Lottie polystars require explicit direction 1 or 3".into());
    }
    let kind = integer(required(object, "sy")?, 1, 2)?;
    let count = static_value(required(object, "pt")?)?;
    let count = if let Some(values) = count.as_array() {
        if values.len() != 1 {
            return Err("Lottie polystar point count must be scalar".into());
        }
        &values[0]
    } else {
        count
    };
    // Exact JSON integers only. as_f64/fract would silently accept a fractional
    // source number rounded to e.g. 3.0; no raw-value second parser is introduced.
    let points = integer(count, 3, 128)
        .map_err(|_| "Lottie polystars need exact JSON integer point counts in 3..128")?
        as usize;
    let position = vector(static_value(required(object, "p")?)?, 1e6, 0.0)?;
    let rotation = scalar_field(object, "r", 10_000.0)?;
    let outer = scalar_field(object, "or", 1e6)?;
    if outer < 0.0 {
        return Err("Lottie polystar radii must be nonnegative".into());
    }
    // Omitted roundness means zero. Supplied values must still be static/valid,
    // including unused polygon inner fields; no animated style is discarded.
    for key in ["os", "is"] {
        if object.contains_key(key) && scalar_field(object, key, 100.0)? != 0.0 {
            return Err("Rounded Lottie polystars are unsupported".into());
        }
    }
    let inner = if kind == 1 {
        Some(scalar_field(object, "ir", 1e6)?)
    } else if object.contains_key("ir") {
        let value = scalar_field(object, "ir", 1e6)?;
        if value < 0.0 {
            return Err("Lottie polystar radii must be nonnegative".into());
        }
        None
    } else {
        None
    };
    if inner.is_some_and(|radius| radius < 0.0) {
        return Err("Lottie polystar radii must be nonnegative".into());
    }
    Ok(Geometry {
        points,
        position,
        rotation,
        outer,
        inner,
        reversed: direction == 3,
    })
}

pub(super) fn parse(object: &Object) -> Result<Vec<SvgCommand>> {
    let geometry = read(object)?;
    if geometry.outer == 0.0 && geometry.inner.unwrap_or(0.0) == 0.0 {
        return Err("Zero-radius Lottie polystar geometry is unsupported".into());
    }
    let count = geometry.points * if geometry.inner.is_some() { 2 } else { 1 };
    let step = std::f64::consts::TAU / count as f64;
    let direction = if geometry.reversed { -1.0 } else { 1.0 };
    // Qualified Bodymovin convention: top first, positive r clockwise in Y-down
    // coordinates; direction 3 reverses traversal without moving that first point.
    // The older/newer specification pseudocode has conflicting signs/inner-Y;
    // this explicitly follows its clockwise field meaning and official renderer.
    let start = geometry.rotation.to_radians() - std::f64::consts::FRAC_PI_2;
    let mut path = Vec::with_capacity(count + 1);
    for index in 0..count {
        let radius = if !index.is_multiple_of(2) {
            geometry.inner.unwrap_or(geometry.outer)
        } else {
            geometry.outer
        };
        let angle = start + direction * index as f64 * step;
        let (sin, cos) = angle.sin_cos();
        let point = [
            geometry.position[0] + radius * cos,
            geometry.position[1] + radius * sin,
        ];
        if point
            .iter()
            .any(|value| !value.is_finite() || value.abs() > 1e6)
        {
            return Err("Lottie polystar vertices exceed supported coordinate bounds".into());
        }
        path.push(if index == 0 {
            SvgCommand::Move(point)
        } else {
            SvgCommand::Line(point)
        });
    }
    path.push(SvgCommand::Close);
    Ok(path)
}
