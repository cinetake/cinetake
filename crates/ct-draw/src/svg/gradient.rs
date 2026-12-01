//! Local unit-axis shaders avoid tiny-skia's short physical-axis solid fallback.
use ct_model::svg::{SvgGradient, SvgGradientSpread, SvgPaint};
use tiny_skia::{
    Color, GradientStop, LinearGradient, Paint, Point, RadialGradient, Shader, SpreadMode,
    Transform,
};

pub(super) fn paint(
    paint: SvgPaint,
    gradients: &[SvgGradient],
    shape_transform: Transform,
) -> Option<Paint<'static>> {
    let Some(index) = paint.gradient else {
        return Some(super::paint(paint));
    };
    let gradient = gradients.get(index)?;
    let [a, b, c, d, e, f] = gradient.shader_basis()?;
    let basis = Transform::from_row(a, b, c, d, e, f);
    let actual = basis.post_concat(shape_transform);
    if !actual.is_finite() || !actual.invert().is_some_and(|inverse| inverse.is_finite()) {
        return None;
    }
    let stops = gradient
        .stops()
        .iter()
        .map(|stop| {
            let [r, g, b, a] = stop.color();
            let color = match stop.opacity {
                // Retain the exact old opaque construction, including f32 rounding.
                None => Color::from_rgba8(r, g, b, a),
                Some(alpha) => {
                    if !alpha.is_finite() || !(0.0..=1.0).contains(&alpha) || a != 255 {
                        return None;
                    }
                    Color::from_rgba(
                        f32::from(r) / 255.0,
                        f32::from(g) / 255.0,
                        f32::from(b) / 255.0,
                        alpha as f32,
                    )?
                }
            };
            Some(GradientStop::new(stop.offset as f32, color))
        })
        .collect::<Option<Vec<_>>>()?;
    let mut shader = match gradient {
        SvgGradient::Linear(_) => LinearGradient::new(
            Point::from_xy(0.0, 0.0),
            Point::from_xy(1.0, 0.0),
            stops,
            match gradient.spread() {
                SvgGradientSpread::Pad => SpreadMode::Pad,
                SvgGradientSpread::Reflect => SpreadMode::Reflect,
                SvgGradientSpread::Repeat => SpreadMode::Repeat,
            },
            basis,
        )?,
        SvgGradient::Radial(radial) => RadialGradient::new(
            {
                let [x, y] = radial.normalized_focal()?;
                Point::from_xy(x, y)
            },
            0.0,
            Point::from_xy(0.0, 0.0),
            1.0,
            stops,
            match gradient.spread() {
                SvgGradientSpread::Pad => SpreadMode::Pad,
                SvgGradientSpread::Reflect => SpreadMode::Reflect,
                SvgGradientSpread::Repeat => SpreadMode::Repeat,
            },
            basis,
        )?,
    };
    if !matches!(
        (gradient, &shader),
        (SvgGradient::Linear(_), Shader::LinearGradient(_))
            | (SvgGradient::Radial(_), Shader::RadialGradient(_))
    ) {
        return None;
    }
    shader.apply_opacity(paint.opacity);
    // The existing default pipeline interpolates the supplied sRGB component
    // numbers directly; no linear-light/gamma conversion is requested here.
    Some(Paint {
        shader,
        ..Paint::default()
    })
}
