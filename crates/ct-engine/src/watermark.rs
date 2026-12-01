//! The project's watermark: a picture drawn over every frame, in the preview and in
//! exports.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use ct_media::{premultiply, scale_premultiplied};
use ct_model::project::{Anchor, Watermark};
use ct_model::{Project, Time};
use ct_render::{Affine2, ImageData, Layer, LayerContent};

use crate::scene_cache::quarter_octave_ceil;

/// Texture key of the watermark (device frames use bit 59).
const KEY: u64 = 1 << 58;
/// Largest decoded edge; logos are small, this only bounds memory for huge pictures
/// (larger ones are scaled down by FFmpeg while decoding).
const MAX_EDGE: u32 = 4096;

/// Where the watermark goes on a `canvas` for a picture of `image` pixels: left, top,
/// width and height in canvas pixels. `None` when it would be invisible.
pub fn watermark_rect(
    canvas: [u32; 2],
    image: [u32; 2],
    watermark: &Watermark,
) -> Option<[f32; 4]> {
    let [cw, ch] = canvas.map(|v| v as f32);
    let [iw, ih] = image.map(|v| v as f32);
    if iw <= 0.0 || ih <= 0.0 || watermark.size.is_nan() || watermark.size <= 0.0 {
        return None;
    }
    let w = watermark.size * cw;
    let h = w * ih / iw;
    let m = watermark.margin;
    let (x, y) = match watermark.anchor {
        Anchor::TopLeft => (m, m),
        Anchor::TopRight => (cw - m - w, m),
        Anchor::BottomLeft => (m, ch - m - h),
        Anchor::BottomRight => (cw - m - w, ch - m - h),
        Anchor::Center => ((cw - w) / 2.0, (ch - h) / 2.0),
    };
    Some([x, y, w, h])
}

/// Why the watermark picture is not drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatermarkError {
    NotFound,
    /// The file is there but cannot be decoded (FFmpeg's message, for the log and
    /// tooltips).
    Unreadable(String),
}

/// A decoded picture with premultiplied alpha, so that scaling it down keeps the
/// colors of soft and transparent edges.
struct Picture {
    /// The picture at its own size (within `MAX_EDGE`), then halved again and again.
    levels: Vec<ImageData>,
    /// The last size made from the levels for the size the picture is shown at.
    scaled: Option<ImageData>,
}

impl Picture {
    fn new(width: u32, height: u32, mut rgba: Vec<u8>) -> Self {
        premultiply(&mut rgba);
        let mut levels = vec![image(width, height, rgba)];
        loop {
            let last = levels.last().expect("level 0");
            if last.width <= 1 || last.height <= 1 {
                break;
            }
            let size = [last.width / 2, last.height / 2];
            let rgba = scale_premultiplied(&last.rgba, [last.width, last.height], size);
            levels.push(image(size[0], size[1], rgba));
        }
        Self {
            levels,
            scaled: None,
        }
    }

    fn size(&self) -> [u32; 2] {
        [self.levels[0].width, self.levels[0].height]
    }

    /// The picture `width` pixels wide, or at its own size when that is smaller.
    /// Smaller sizes come from the nearest larger level, so making one takes little
    /// time; the last one is kept.
    fn at_width(&mut self, width: u32) -> ImageData {
        let [w, h] = self.size();
        if width >= w {
            return self.levels[0].clone();
        }
        let width = width.max(1);
        let height = ((width as f64 * h as f64 / w as f64).round() as u32).max(1);
        if let Some(scaled) = &self.scaled
            && [scaled.width, scaled.height] == [width, height]
        {
            return scaled.clone();
        }
        let level = self
            .levels
            .iter()
            .rev()
            .find(|l| l.width >= width)
            .unwrap_or(&self.levels[0]);
        if [level.width, level.height] == [width, height] {
            return level.clone();
        }
        let rgba = scale_premultiplied(&level.rgba, [level.width, level.height], [width, height]);
        let scaled = image(width, height, rgba);
        self.scaled = Some(scaled.clone());
        scaled
    }
}

fn image(width: u32, height: u32, rgba: Vec<u8>) -> ImageData {
    ImageData {
        key: KEY,
        // Another file (or a newer version of this one) under the same key.
        serial: ImageData::next_serial(),
        width,
        height,
        rgba: Arc::new(rgba),
    }
}

/// What was loaded last: one file as it was then (whether it was there, and its
/// modification time).
struct Entry {
    path: PathBuf,
    state: (bool, Option<SystemTime>),
    picture: Result<Picture, WatermarkError>,
}

/// The decoded watermark picture: decoded once per file and modification time, and
/// scaled from there to the size it is shown at (changing the size never decodes the
/// file again).
#[derive(Default)]
pub struct WatermarkCache {
    entry: Option<Entry>,
    loads: usize,
}

impl WatermarkCache {
    /// The entry of `path`, decoded when the file is new or was changed (one look at
    /// the file system per call). A file that is missing now may be there later, and
    /// one that cannot be decoded may be replaced: only their state is cached, and
    /// they are logged once.
    fn entry(&mut self, path: &Path) -> &mut Entry {
        let meta = std::fs::metadata(path).ok().filter(|m| m.is_file());
        let state = (meta.is_some(), meta.and_then(|m| m.modified().ok()));
        if self
            .entry
            .as_ref()
            .is_none_or(|e| e.path != path || e.state != state)
        {
            let picture = if state.0 {
                self.loads += 1;
                ct_media::thumbnail(path, Time::ZERO, MAX_EDGE, MAX_EDGE)
                    .map(|frame| Picture::new(frame.width, frame.height, frame.rgba))
                    .map_err(|err| {
                        log::warn!("watermark {} unreadable: {err}", path.display());
                        WatermarkError::Unreadable(err.to_string())
                    })
            } else {
                log::warn!("watermark {} not found", path.display());
                Err(WatermarkError::NotFound)
            };
            self.entry = Some(Entry {
                path: path.to_owned(),
                state,
                picture,
            });
        }
        self.entry.as_mut().expect("just loaded")
    }

    /// The picture at `path` (premultiplied alpha) about `width` pixels wide, at most
    /// at its own size, and that size. `None` when the file cannot be used
    /// ([`WatermarkCache::status`] tells why).
    pub fn image(&mut self, path: &Path, width: u32) -> Option<(ImageData, [u32; 2])> {
        let picture = self.entry(path).picture.as_mut().ok()?;
        Some((picture.at_width(width), picture.size()))
    }

    /// The size of the picture at `path`, or why it cannot be drawn.
    pub fn status(&mut self, path: &Path) -> Result<[u32; 2], WatermarkError> {
        match &self.entry(path).picture {
            Ok(picture) => Ok(picture.size()),
            Err(err) => Err(err.clone()),
        }
    }

    /// How often a file was decoded (for tests and diagnostics).
    pub fn loads(&self) -> usize {
        self.loads
    }
}

/// The watermark layer for `project`, decoded for `pixel_scale` target pixels per
/// canvas pixel; `None` when there is no (enabled, loadable) watermark.
pub(crate) fn watermark_layer(
    project: &Project,
    pixel_scale: f32,
    cache: &mut WatermarkCache,
) -> Option<Layer> {
    let watermark = project
        .settings
        .watermark
        .as_ref()
        .filter(|w| w.enabled && !w.path.as_os_str().is_empty() && w.opacity > 0.0)?;
    let canvas = project.settings.canvas;
    // Scaled to a little above the size it is shown at (in steps, so resizing the
    // preview does not scale it again constantly): an area average looks better than
    // the GPU's sampler shrinking it a lot.
    let shown = watermark.size * canvas[0] as f32 * pixel_scale;
    let width = quarter_octave_ceil(shown)
        .ceil()
        .clamp(1.0, MAX_EDGE as f32) as u32;
    let (image, size) = cache.image(&watermark.path, width)?;
    let [x, y, w, h] = watermark_rect(canvas, size, watermark)?;
    let mut layer = Layer::new(
        LayerContent::PremultipliedImage(image),
        Affine2::rect([x + w / 2.0, y + h / 2.0], [w, h], 0.0),
    );
    layer.opacity = watermark.opacity.clamp(0.0, 1.0);
    Some(layer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangles_per_anchor() {
        let canvas = [1920, 1080];
        // A 2:1 logo, a tenth of the canvas wide, 20 px from the edges.
        let rect = |anchor| {
            let w = Watermark {
                anchor,
                size: 0.1,
                margin: 20.0,
                ..Watermark::default()
            };
            watermark_rect(canvas, [400, 200], &w).unwrap()
        };
        assert_eq!(rect(Anchor::TopLeft), [20.0, 20.0, 192.0, 96.0]);
        assert_eq!(rect(Anchor::TopRight), [1708.0, 20.0, 192.0, 96.0]);
        assert_eq!(rect(Anchor::BottomLeft), [20.0, 964.0, 192.0, 96.0]);
        assert_eq!(rect(Anchor::BottomRight), [1708.0, 964.0, 192.0, 96.0]);
        assert_eq!(rect(Anchor::Center), [864.0, 492.0, 192.0, 96.0]);
        let none = Watermark {
            size: 0.0,
            ..Watermark::default()
        };
        assert_eq!(watermark_rect(canvas, [400, 200], &none), None);
        assert_eq!(
            watermark_rect(canvas, [0, 200], &Watermark::default()),
            None
        );
    }

    #[test]
    fn missing_files_draw_nothing() {
        let path = std::env::temp_dir().join("ct-no-such-watermark.png");
        let mut p = Project::default();
        p.settings.watermark = Some(Watermark {
            path: path.clone(),
            ..Watermark::default()
        });
        let mut cache = WatermarkCache::default();
        assert!(watermark_layer(&p, 1.0, &mut cache).is_none());
        assert!(watermark_layer(&p, 1.0, &mut cache).is_none(), "remembered");
        assert_eq!(cache.status(&path), Err(WatermarkError::NotFound));
        // Disabled or unset: nothing either.
        p.settings.watermark = Some(Watermark {
            enabled: false,
            ..Watermark::default()
        });
        assert!(watermark_layer(&p, 1.0, &mut cache).is_none());
    }

    #[test]
    fn files_that_cannot_be_decoded_say_so() {
        let path =
            std::env::temp_dir().join(format!("ct-watermark-garbage-{}.png", std::process::id()));
        std::fs::write(&path, b"this is not a picture").unwrap();
        let mut cache = WatermarkCache::default();
        let status = cache.status(&path);
        assert!(
            matches!(status, Err(WatermarkError::Unreadable(_))),
            "{status:?}"
        );
        assert!(cache.image(&path, 100).is_none());
        assert_eq!(cache.loads(), 1, "tried once, not every frame");
        std::fs::remove_file(&path).ok();
        assert_eq!(cache.status(&path), Err(WatermarkError::NotFound));
    }

    #[test]
    fn scaling_keeps_soft_edges_bright() {
        // A white 8×8 square on transparent black, its edge half covered: shrinking
        // the premultiplied picture keeps white wherever anything is left.
        let (w, h) = (16u32, 16u32);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 4..12 {
            for x in 3..12 {
                let a = if x == 3 { 128 } else { 255 };
                rgba[((y * w + x) * 4) as usize..][..4].copy_from_slice(&[255, 255, 255, a]);
            }
        }
        let mut picture = Picture::new(w, h, rgba);
        for width in [8, 5, 3] {
            let image = picture.at_width(width);
            for px in image.rgba.as_chunks::<4>().0 {
                // Premultiplied white: every color channel equals alpha.
                assert!(
                    px[..3].iter().all(|&c| c.abs_diff(px[3]) <= 1),
                    "{width} px: {px:?}"
                );
            }
        }
        // Areas are averaged: half of the picture is covered by half its rows.
        let half = picture.at_width(2);
        let total: u32 = half
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|px| px[3] as u32)
            .sum();
        let expected = (8 * 8 + 4) as f32 * 255.0 / 64.0;
        assert!((total as f32 - expected).abs() < 6.0, "{total}");
    }

    #[test]
    fn levels_and_sizes() {
        let mut picture = Picture::new(100, 40, vec![255; 100 * 40 * 4]);
        let sizes: Vec<_> = picture.levels.iter().map(|l| [l.width, l.height]).collect();
        assert_eq!(
            sizes,
            [[100, 40], [50, 20], [25, 10], [12, 5], [6, 2], [3, 1]]
        );
        let own = picture.at_width(400);
        assert_eq!([own.width, own.height], [100, 40], "never enlarged");
        assert_eq!(own.serial, picture.levels[0].serial);
        let level = picture.at_width(50);
        assert_eq!(level.serial, picture.levels[1].serial, "a level as it is");
        let scaled = picture.at_width(30);
        assert_eq!([scaled.width, scaled.height], [30, 12]);
        assert_eq!(picture.at_width(30).serial, scaled.serial, "kept");
        assert!(scaled.rgba.iter().all(|&v| v == 255));
    }
}
