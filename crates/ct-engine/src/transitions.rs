//! Complete-picture transitions, after clip styles, frames, cursors and mattes.
use ct_model::transition::PictureTransition;
use ct_render::{
    Affine2, Effect, EffectKind, Layer, LayerContent, LayerStyle, MaskStyle, Projective2, Scene,
};

/// Undoes the picture transition for canvas hit testing, including revealed areas.
pub(crate) fn source_point(
    transition: PictureTransition,
    canvas: [u32; 2],
    point: [f32; 2],
) -> Option<[f32; 2]> {
    let frame = transition.frame();
    if frame.opacity <= 0.0 {
        return None;
    }
    let [w, h] = canvas.map(|value| value as f32);
    if let Some(radius) = frame.iris {
        let inside = (point[0] - w / 2.0).hypot(point[1] - h / 2.0) <= w.hypot(h) * radius / 2.0;
        if inside == frame.iris_inverted {
            return None;
        }
    }
    let unit_point = |quad: [[f32; 2]; 4]| {
        Projective2::quad(quad.map(|[x, y]| [x * w, y * h]))?
            .inverse()?
            .apply(point)
    };
    let inside = |[x, y]: [f32; 2]| (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y);
    if let Some(quad) = frame.exclude_quad
        && unit_point(quad).is_some_and(inside)
    {
        return None;
    }
    if let Some(quad) = frame.quad {
        let point = unit_point(quad)?;
        return inside(point).then_some([point[0] * w, point[1] * h]);
    }
    Some(point)
}

pub(crate) fn apply(
    mut layers: Vec<Layer>,
    canvas: [u32; 2],
    transition: PictureTransition,
) -> Vec<Layer> {
    let frame = transition.frame();
    if frame.opacity <= 0.0 {
        return Vec::new();
    }
    if frame == Default::default() {
        return layers;
    }
    let [w, h] = canvas.map(|value| value as f32);
    let transform = Affine2::rect([w / 2.0, h / 2.0], [w, h], 0.0);
    if frame.blur > 0.0 {
        let mut blur = Layer::new(
            LayerContent::Effect(Effect {
                kind: EffectKind::Blur {
                    radius: frame.blur * w.min(h),
                },
                ellipse: false,
                feather: 0.0,
            }),
            transform,
        );
        // Replace the isolated picture, including its alpha. Alpha-over would retain
        // a sharp copy underneath translucent blurred edges.
        blur.replace = true;
        layers.push(blur);
    }
    let mut layer = Layer::new(
        LayerContent::Composition(Box::new(Scene {
            size: canvas,
            background: [0.0; 4],
            layers,
        })),
        transform,
    );
    layer.opacity = frame.opacity;
    layer.fade = [0.0, 0.0, 0.0, frame.shade];
    if let Some(radius) = frame.iris {
        let radius = w.hypot(h) * radius / 2.0;
        layer.style = Some(Box::new(LayerStyle {
            mask: Some(MaskStyle {
                ellipse: true,
                rect: [
                    0.5 - radius / w,
                    0.5 - radius / h,
                    0.5 + radius / w,
                    0.5 + radius / h,
                ],
                radius: 0.0,
                feather: 0.0,
                invert: frame.iris_inverted,
            }),
            ..Default::default()
        }));
    }
    if let Some(points) = frame.quad {
        let Some(warp) = Projective2::quad(points.map(|[x, y]| [x * w, y * h])) else {
            return Vec::new();
        };
        layer.perspective = Some(warp);
    }
    if let Some(points) = frame.exclude_quad
        && let Some(warp) = Projective2::quad(points.map(|[x, y]| [x * w, y * h]))
    {
        let mut mask = Layer::new(LayerContent::Solid([1.0; 4]), transform);
        mask.perspective = Some(warp);
        layer.matte = Some(Box::new(ct_render::LayerMatte {
            layers: vec![mask],
            mode: ct_render::MatteMode::AlphaInverted,
            backdrop: None,
        }));
    }
    vec![layer]
}
