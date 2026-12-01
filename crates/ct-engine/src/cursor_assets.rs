//! Original procedural pointer shapes and bounded custom-image decoding.

use ct_model::Time;
use ct_model::cursor_edit::{BuiltInCursor, CursorReplacement};
use ct_render::ImageData;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::SystemTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CursorAssetError {
    Missing,
    Unreadable,
    TooLarge,
}
type Picture = (ImageData, [f32; 2]);
type Fingerprint = Option<(u64, Option<SystemTime>)>;
struct CustomEntry {
    fingerprint: Fingerprint,
    image: Result<ImageData, CursorAssetError>,
}

#[derive(Default)]
pub struct CursorAssets {
    custom: HashMap<PathBuf, CustomEntry>,
}

impl CursorAssets {
    pub fn image(&mut self, replacement: &CursorReplacement) -> Result<Picture, CursorAssetError> {
        match replacement {
            CursorReplacement::BuiltIn(shape) => Ok(builtin_at_scale(*shape, 1.0)),
            CursorReplacement::Custom { path, hotspot } => {
                let key = path.canonicalize().unwrap_or_else(|_| path.clone());
                let fingerprint = std::fs::metadata(&key)
                    .ok()
                    .filter(|m| m.is_file())
                    .map(|m| (m.len(), m.modified().ok()));
                if self
                    .custom
                    .get(&key)
                    .is_none_or(|entry| entry.fingerprint != fingerprint)
                {
                    let image = load(&key, fingerprint);
                    if let Err(error) = &image {
                        log::warn!("custom cursor {} unavailable: {error:?}", key.display());
                    }
                    self.custom
                        .insert(key.clone(), CustomEntry { fingerprint, image });
                }
                let image = self.custom[&key].image.clone()?;
                let point = [
                    hotspot[0] * (image.width.saturating_sub(1)) as f32,
                    hotspot[1] * (image.height.saturating_sub(1)) as f32,
                ];
                Ok((image, point))
            }
        }
    }

    /// Generated shapes keep their logical size/hotspot while rasterizing for the
    /// final output scale. Recorded and custom bitmaps retain their native detail.
    pub fn image_at_scale(
        &mut self,
        replacement: &CursorReplacement,
        scale: f32,
    ) -> Result<(ImageData, [f32; 2], f32), CursorAssetError> {
        if let CursorReplacement::BuiltIn(shape) = replacement {
            let (image, hotspot) = builtin_at_scale(*shape, scale);
            let factor = image.width as f32 / 32.0;
            Ok((image, hotspot, factor))
        } else {
            self.image(replacement)
                .map(|(image, hotspot)| (image, hotspot, 1.0))
        }
    }
}

fn builtin_at_scale(shape: BuiltInCursor, scale: f32) -> Picture {
    // Seven lazy levels per shape, globally shared between overview, nested
    // groups and export. Keys/pixels never change and total storage is bounded.
    static LEVELS: [[OnceLock<Picture>; 7]; 3] = [const { [const { OnceLock::new() }; 7] }; 3];
    let level = scale.max(1.0).log2().ceil().clamp(0.0, 6.0) as usize;
    let index = match shape {
        BuiltInCursor::Arrow => 0,
        BuiltInCursor::Ring => 1,
        BuiltInCursor::Crosshair => 2,
    };
    LEVELS[index][level]
        .get_or_init(|| builtin(shape, 32 << level))
        .clone()
}

fn load(path: &std::path::Path, fingerprint: Fingerprint) -> Result<ImageData, CursorAssetError> {
    let (length, _) = fingerprint.ok_or(CursorAssetError::Missing)?;
    if length > 32 * 1024 * 1024 {
        return Err(CursorAssetError::TooLarge);
    }
    let info = ct_media::probe(path).map_err(|_| CursorAssetError::Unreadable)?;
    let video = info
        .video
        .first()
        .filter(|_| info.is_still_image)
        .ok_or(CursorAssetError::Unreadable)?;
    if u64::from(video.width) * u64::from(video.height) > 16 * 1024 * 1024 {
        return Err(CursorAssetError::TooLarge);
    }
    let frame = ct_media::thumbnail(path, Time::ZERO, 512, 512)
        .map_err(|_| CursorAssetError::Unreadable)?;
    Ok(image(frame.width, frame.height, frame.rgba))
}

fn image(width: u32, height: u32, rgba: Vec<u8>) -> ImageData {
    ImageData {
        key: (1 << 53) | ImageData::next_serial(),
        serial: ImageData::next_serial(),
        width,
        height,
        rgba: Arc::new(rgba),
    }
}

fn builtin(shape: BuiltInCursor, edge: usize) -> Picture {
    let factor = edge as f32 / 32.0;
    let mut rgba = vec![0; edge * edge * 4];
    for y in 0..edge {
        for x in 0..edge {
            let mut white = 0;
            let mut covered = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let p = [
                        (x as f32 + (sx as f32 + 0.5) / 4.0) / factor,
                        (y as f32 + (sy as f32 + 0.5) / 4.0) / factor,
                    ];
                    let (inside, light) = match shape {
                        BuiltInCursor::Arrow => {
                            let polygon = [[5.0, 3.0], [26.0, 18.0], [16.0, 19.0], [12.0, 29.0]];
                            let inside = polygon_contains(&polygon, p);
                            let distance = (0..4)
                                .map(|i| segment_distance(p, polygon[i], polygon[(i + 1) % 4]))
                                .fold(f32::INFINITY, f32::min);
                            (inside, inside && distance > 1.2)
                        }
                        BuiltInCursor::Ring => {
                            let d = (p[0] - 16.0).hypot(p[1] - 16.0);
                            ((9.0..=13.0).contains(&d), (10.0..=12.0).contains(&d))
                        }
                        BuiltInCursor::Crosshair => {
                            let [x, y] = [(p[0] - 16.0).abs(), (p[1] - 16.0).abs()];
                            (
                                (x <= 2.0 && y <= 13.0) || (y <= 2.0 && x <= 13.0),
                                (x <= 0.8 && y <= 12.0) || (y <= 0.8 && x <= 12.0),
                            )
                        }
                    };
                    covered += u32::from(inside);
                    white += u32::from(light);
                }
            }
            let offset = (y * edge + x) * 4;
            if let Some(value) = (255 * white).checked_div(covered) {
                rgba[offset..offset + 3].fill(value as u8);
                rgba[offset + 3] = (255 * covered / 16) as u8;
            }
        }
    }
    (
        image(edge as u32, edge as u32, rgba),
        if shape == BuiltInCursor::Arrow {
            [5.0, 3.0]
        } else {
            [16.0, 16.0]
        }
        .map(|value| value * factor),
    )
}
fn polygon_contains(points: &[[f32; 2]; 4], p: [f32; 2]) -> bool {
    let mut inside = false;
    for i in 0..4 {
        let a = points[i];
        let b = points[(i + 1) % 4];
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            inside = !inside;
        }
    }
    inside
}
fn segment_distance(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]))
        .clamp(0.0, 1.0);
    (p[0] - a[0] - t * d[0]).hypot(p[1] - a[1] - t * d[1])
}
