//! Raster demand follows the final quad, including all ancestor cameras. Ordinary
//! layers stay direct draws; only existing composition boundaries need a texture.
use ct_render::{Layer, LayerContent, Scene};

const MAX_EDGE: f32 = 4096.0;

pub(crate) fn prepare(scene: &mut Scene) {
    prepare_layers(&mut scene.layers, scene.size);
}

fn prepare_layers(layers: &mut [Layer], viewport: [u32; 2]) {
    for layer in layers {
        let aligned = super::viewport::pixel_aligned(layer, viewport);
        // Derive demand from the original logical picture, before viewport UV
        // remapping. Reconstructing its size from large cropped UV values loses
        // precision and can ceil an exact 2x raster to an extra pixel. Perspective
        // bends this same picture; it must not change its sampling grid.
        let demand = if let LayerContent::Composition(inner) = &layer.content {
            let source = [
                inner.size[0].max(1) as f32 * (layer.uv[2] - layer.uv[0]).abs().max(1e-6),
                inner.size[1].max(1) as f32 * (layer.uv[3] - layer.uv[1]).abs().max(1e-6),
            ];
            (layer.transform.a.hypot(layer.transform.b) / source[0])
                .max(layer.transform.c.hypot(layer.transform.d) / source[1])
        } else {
            1.0
        };
        if !aligned {
            super::viewport::crop(layer, viewport);
        }
        if let LayerContent::Composition(inner) = &mut layer.content {
            let ratio = demand.min(MAX_EDGE / inner.size[0].max(inner.size[1]).max(1) as f32);
            let target = inner
                .size
                .map(|size| (size as f32 * ratio).ceil().max(1.0) as u32);
            if target != inner.size {
                // Do not rescale child rasters here: they each get their own demand
                // from the newly scaled quad on the following recursive pass.
                crate::composition::scale_scene_geometry(inner, target);
            }
            prepare(inner);
        }
        crate::motion_blur::prepare_layer(layer, viewport);
        if let Some(matte) = &mut layer.matte {
            prepare_layers(&mut matte.layers, viewport);
            if let Some(backdrop) = &mut matte.backdrop {
                prepare(backdrop);
            }
        }
    }
}
