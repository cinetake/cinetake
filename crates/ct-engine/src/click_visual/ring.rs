//! Lazy original ring artwork for output magnification, with immutable mip keys.
use ct_model::Annotation;
use ct_model::annotation::{ShapeKind, ShapeStyle, Stroke};
use ct_render::ImageData;
use std::sync::{Arc, OnceLock};

pub(crate) fn ring(output_diameter: f32) -> Option<(ImageData, f32)> {
    static LEVELS: [OnceLock<Option<(ImageData, f32)>>; 6] = [const { OnceLock::new() }; 6];
    let level = (output_diameter / 128.0)
        .max(1.0)
        .log2()
        .ceil()
        .clamp(0.0, 5.0) as usize;
    LEVELS[level]
        .get_or_init(|| {
            let annotation = Annotation {
                size: [128.0; 2],
                style: ShapeStyle {
                    fill: None,
                    stroke: Some(Stroke {
                        color: [255; 4],
                        width: 7.0,
                        dashed: false,
                    }),
                    corner_radius: 0.0,
                    shadow: None,
                },
                ..Annotation::shape(ShapeKind::Ellipse, [255; 4])
            };
            ct_draw::rasterize(&annotation, (1 << level) as f32).map(|raster| {
                (
                    ImageData {
                        key: (1 << 60) | (0x100 + level as u64),
                        serial: 1,
                        width: raster.width,
                        height: raster.height,
                        rgba: Arc::new(raster.rgba),
                    },
                    raster.margin,
                )
            })
        })
        .clone()
}
