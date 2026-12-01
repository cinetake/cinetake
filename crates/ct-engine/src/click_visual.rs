//! Original target artwork, shared by every composition/render size.
use ct_render::ImageData;
use std::sync::{Arc, OnceLock};

mod ring;
pub(crate) use ring::ring;

pub(crate) fn target(output_diameter: f32) -> (ImageData, f32) {
    if output_diameter >= 256.0 {
        static LARGE: [OnceLock<ImageData>; 5] = [const { OnceLock::new() }; 5];
        let level = (output_diameter.log2().floor() as usize)
            .saturating_sub(8)
            .min(4);
        let size = 256 << level;
        let image = LARGE[level].get_or_init(|| ImageData {
            key: (1 << 60) | (9 + level as u64),
            serial: 1,
            width: size,
            height: size,
            rgba: Arc::new(draw(size)),
        });
        return (image.clone(), 0.0);
    }
    // A thin 128px target can disappear under bilinear minification: none of a
    // small picture's samples need hit a stroke. Eight area-filtered levels retain
    // its coverage, with fixed keys and bounded storage across zooms and exports.
    static LEVELS: OnceLock<Vec<ImageData>> = OnceLock::new();
    let levels = LEVELS.get_or_init(|| {
        let mut rgba = draw(128);
        let mut levels = Vec::with_capacity(8);
        let mut size = 128;
        loop {
            let next = (size > 1).then(|| half(&rgba, size));
            levels.push(ImageData {
                key: (1 << 60) | (levels.len() as u64 + 1),
                serial: 1,
                width: size,
                height: size,
                rgba: Arc::new(rgba),
            });
            let Some(next) = next else { break };
            rgba = next;
            size /= 2;
        }
        levels
    });
    let image = levels
        .iter()
        .find(|image| image.width as f32 <= output_diameter.max(1.0))
        .unwrap_or_else(|| levels.last().unwrap());
    (image.clone(), 0.0)
}

fn draw(size: u32) -> Vec<u8> {
    let factor = size as f32 / 128.0;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (x, y) = (
                (x as f32 + 0.5) / factor - 64.0,
                (y as f32 + 0.5) / factor - 64.0,
            );
            let radius = x.hypot(y);
            let ring = (radius - 42.0).abs() - 1.5;
            let dot = radius - 4.0;
            let extent = x.abs().max(y.abs());
            let arm = (x.abs().min(y.abs()) - 1.5)
                .max(10.0 - extent)
                .max(extent - 57.0);
            let alpha =
                ((0.5 - ring.min(dot).min(arm) * factor).clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba.extend_from_slice(&[alpha; 4]);
        }
    }
    rgba
}

fn half(rgba: &[u8], size: u32) -> Vec<u8> {
    let mut filtered = Vec::with_capacity((size * size) as usize);
    for y in 0..size / 2 {
        for x in 0..size / 2 {
            let mut alpha = 0_u16;
            for dy in 0..2 {
                for dx in 0..2 {
                    alpha += u16::from(rgba[(((y * 2 + dy) * size + x * 2 + dx) * 4) as usize]);
                }
            }
            filtered.extend_from_slice(&[((alpha + 2) / 4) as u8; 4]);
        }
    }
    filtered
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn raster_levels_have_fixed_keys_and_bounded_storage() {
        let mut variants = std::collections::HashMap::new();
        for diameter in 1..=512 {
            let (image, _) = target(diameter as f32);
            assert!(image.width <= diameter as u32);
            assert_eq!(image.width, image.height);
            assert_eq!(image.rgba.len(), (image.width * image.height * 4) as usize);
            if let Some((serial, bytes)) = variants.insert(image.key, (image.serial, image.rgba)) {
                let (again, _) = target(diameter as f32);
                assert_eq!(again.serial, serial);
                assert_eq!(again.rgba, bytes, "a fixed key never changes its pixels");
            }
        }
        assert_eq!(variants.len(), 10);
        assert_eq!(
            variants
                .values()
                .map(|(_, bytes)| bytes.len())
                .sum::<usize>(),
            1_398_100
        );
        let widths: HashSet<_> = (0..=7)
            .map(|level| target((1 << level) as f32).0.width)
            .collect();
        assert_eq!(widths.len(), 8);
    }
}
