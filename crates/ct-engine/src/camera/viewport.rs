//! Restrict intermediate textures to the source pixels that can reach the output.
//! Outer quads, perspective, masks and hit geometry retain their original space.
use ct_render::{EffectKind, Layer, LayerContent, Projective2, Scene};

/// A fully visible affine window can be drawn directly on the output pixel grid.
/// Keeping a huge original quad and huge UV offsets instead loses interpolation
/// precision; fractional zoom also introduces an unnecessary second resampling.
pub(super) fn pixel_aligned(layer: &mut Layer, viewport: [u32; 2]) -> bool {
    if layer.style.is_some()
        || layer.perspective.is_some()
        || layer.transform.b != 0.0
        || layer.transform.c != 0.0
    {
        return false;
    }
    let LayerContent::Composition(inner) = &mut layer.content else {
        return false;
    };
    let t = layer.transform;
    let scale = [
        t.a / (inner.size[0] as f32 * (layer.uv[2] - layer.uv[0])),
        t.d / (inner.size[1] as f32 * (layer.uv[3] - layer.uv[1])),
    ];
    if !scale[0].is_finite() || scale[0] <= 0.0 || (scale[0] - scale[1]).abs() > 1e-5 {
        return false;
    }
    let Some(margin) = sampling_margin(&inner.layers) else {
        return false;
    };
    let margin = (margin * scale[0]).ceil();
    let start = [-margin; 2];
    let end = viewport.map(|value| value as f32 + margin);
    // Do not change clipping at the original group's canvas boundary. The generic
    // path retains that boundary when it enters the sampling window.
    if t.tx > start[0] || t.ty > start[1] || t.tx + t.a < end[0] || t.ty + t.d < end[1] {
        return false;
    }
    let size = std::array::from_fn(|axis| (end[axis] - start[axis]) as u32);
    if size.into_iter().any(|side| side > 4096) {
        return false;
    }
    let offset = [
        t.tx - layer.uv[0] * inner.size[0] as f32 * scale[0] - start[0],
        t.ty - layer.uv[1] * inner.size[1] as f32 * scale[0] - start[1],
    ];
    super::CameraMap {
        scale: scale[0],
        offset,
    }
    .map_layers(&mut inner.layers);
    owner_size(inner, size);
    layer.transform = ct_render::Affine2::rect(
        std::array::from_fn(|axis| start[axis] + size[axis] as f32 / 2.0),
        size.map(|side| side as f32),
        0.0,
    );
    layer.uv = Layer::FULL_UV;
    true
}

pub(super) fn crop(layer: &mut Layer, viewport: [u32; 2]) {
    let inverse = layer
        .perspective
        .unwrap_or_else(|| Projective2::affine(layer.transform))
        .inverse();
    let Some(inverse) = inverse else {
        return;
    };
    // A source outside the output can contribute through a shifted shadow or
    // glow. Expand in output pixels before taking the inverse owner mapping.
    let support = layer.style.as_ref().map_or(0.0, |style| {
        style
            .shadow
            .map_or(0.0, |shadow| {
                shadow.offset[0].abs().max(shadow.offset[1].abs()) + shadow.blur * 3.0
            })
            .max(style.glow.map_or(0.0, |glow| glow.radius * 3.0))
    });
    let LayerContent::Composition(inner) = &mut layer.content else {
        return;
    };
    let [w, h] = viewport.map(|value| value as f32);
    let mut low = [f32::INFINITY; 2];
    let mut high = [f32::NEG_INFINITY; 2];
    for point in [
        [-support, -support],
        [w + support, -support],
        [w + support, h + support],
        [-support, h + support],
    ] {
        let Some(point) = inverse.apply(point) else {
            return;
        };
        for axis in 0..2 {
            low[axis] = low[axis].min(point[axis]);
            high[axis] = high[axis].max(point[axis]);
        }
    }
    let Some(margin) = sampling_margin(&inner.layers) else {
        return;
    };
    let original = inner.size;
    let mut begin = [0.0; 2];
    let mut end = [0.0; 2];
    for axis in 0..2 {
        let span = layer.uv[axis + 2] - layer.uv[axis];
        if span <= 0.0 || !low[axis].is_finite() || !high[axis].is_finite() {
            return;
        }
        let side = original[axis] as f32;
        begin[axis] = ((layer.uv[axis] + low[axis].clamp(0.0, 1.0) * span) * side - margin)
            .floor()
            .clamp(0.0, side);
        end[axis] = ((layer.uv[axis] + high[axis].clamp(0.0, 1.0) * span) * side + margin)
            .ceil()
            .clamp(0.0, side);
        if end[axis] - begin[axis] < 1.0 {
            return;
        }
    }
    let cropped = std::array::from_fn(|axis| (end[axis] - begin[axis]) as u32);
    if cropped == original {
        return;
    }
    for axis in 0..2 {
        for edge in [axis, axis + 2] {
            layer.uv[edge] =
                (layer.uv[edge] * original[axis] as f32 - begin[axis]) / cropped[axis] as f32;
        }
    }
    super::CameraMap {
        scale: 1.0,
        offset: begin.map(|value| -value),
    }
    .map_layers(&mut inner.layers);
    owner_size(inner, cropped);
}

fn owner_size(scene: &mut Scene, size: [u32; 2]) {
    scene.size = size;
    layers_owner_size(&mut scene.layers, size);
}

fn layers_owner_size(layers: &mut [Layer], size: [u32; 2]) {
    for layer in layers {
        if let Some(matte) = &mut layer.matte {
            if let Some(backdrop) = &mut matte.backdrop {
                owner_size(backdrop, size);
            }
            layers_owner_size(&mut matte.layers, size);
        }
    }
}

/// Sequential filters can compound their reach. Preserve that support before
/// cropping, so blur/pixelation does not clamp to a new artificial viewport edge.
fn sampling_margin(layers: &[Layer]) -> Option<f32> {
    let mut margin = 2.0_f32;
    for layer in layers {
        if let LayerContent::Effect(effect) = layer.content {
            margin += match effect.kind {
                EffectKind::Blur { radius } => radius.max(0.0) * 3.0,
                EffectKind::Pixelate { block } => block.max(0.0),
                // A magnifier can sample a distant center; keep its full source.
                EffectKind::Magnify { .. } => return None,
                _ => 0.0,
            };
        }
        if let Some(style) = &layer.style {
            margin += style.shadow.map_or(0.0, |shadow| {
                shadow.blur + shadow.offset[0].abs().max(shadow.offset[1].abs())
            });
            margin += style.glow.map_or(0.0, |glow| glow.radius);
        }
        if let Some(matte) = &layer.matte {
            margin += sampling_margin(&matte.layers)?;
            if let Some(backdrop) = &matte.backdrop {
                margin += sampling_margin(&backdrop.layers)?;
            }
        }
    }
    Some(margin)
}
