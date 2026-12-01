//! Data the scene builder keeps between frames: drawn annotations, loaded cursor
//! files with their shape images, the click ring image, LUT filters, device frames
//! and the watermark picture.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use ct_model::annotation::{ShapeKind, ShapeStyle, Stroke};
use ct_model::cursor::CursorTrack;
use ct_model::{Annotation, MediaId};
use ct_render::{ImageData, LutData};

use crate::annotations::AnnotationCache;
use crate::device_frames::DeviceFrameCache;
use crate::lut::LutError;
use crate::watermark::WatermarkCache;

/// Texture key ranges (media frames use clip ids, annotations bit 62).
const CURSOR_KEY_BIT: u64 = 1 << 61;
const RING_KEY: u64 = 1 << 60;
const LUT_KEY_BIT: u64 = 1 << 57;
/// Edge length of the click ring raster (scaled by the compositor).
pub const RING_SIZE: f32 = 128.0;

/// A loaded cursor file and the textures of the shapes drawn from it so far.
struct CursorEntry {
    track: Arc<CursorTrack>,
    /// By shape id. Every recording numbers its shapes from 1, so the ids only mean
    /// something within one file.
    images: HashMap<u32, ImageData>,
}

struct EditedCursor {
    edits: ct_model::cursor_edit::CursorPathEdits,
    track: Arc<CursorTrack>,
    controls: Arc<Vec<ct_model::cursor::CursorSample>>,
}

/// A LUT file as read at its modification time.
struct LutEntry {
    modified: Option<SystemTime>,
    lut: Result<(LutData, LutInfo), LutError>,
}

/// What a usable LUT file holds.
#[derive(Debug, Clone, PartialEq)]
pub struct LutInfo {
    pub size: u32,
    pub title: Option<String>,
}

/// A failed new-format group/local transform at the actual sampled source frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error(
    "Lottie group transform cannot be represented at authored source frame {source_frame} (clip {clip:?})"
)]
pub struct LottieSampleError {
    pub clip: ct_model::ClipId,
    pub source_frame: i32,
}

/// The shared pre-render refusal boundary; legacy artwork errors keep their type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SceneSampleError {
    #[error(transparent)]
    Lottie(#[from] LottieSampleError),
    #[error(transparent)]
    MotionBlur(#[from] MotionBlurSampleError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("motion blur camera sampling refused for clip {clip:?}: {reason}")]
pub struct MotionBlurSampleError {
    pub clip: ct_model::ClipId,
    pub reason: MotionBlurSampleFailure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MotionBlurSampleFailure {
    #[error("invalid owning-composition camera")]
    InvalidCamera,
    #[error("moving camera with a post-exposure picture transition is unsupported")]
    UnsupportedPictureTransition,
    #[error("camera-compensated sample transform is not finite")]
    InvalidTransform,
}

#[derive(Default)]
pub struct SceneCache {
    max_texture_dimension: Option<u32>,
    pub cursor_assets: crate::cursor_assets::CursorAssets,
    edited_cursors: HashMap<(ct_model::ClipId, MediaId, PathBuf), EditedCursor>,
    pub(crate) groups: HashMap<ct_model::ClipId, Box<SceneCache>>,
    pub matte_media: crate::mattes::MediaMatteCache,
    pub annotations: AnnotationCache,
    pub(crate) svg_rasters: crate::svg_rasters::SvgCache,
    sample_error: Option<SceneSampleError>,
    /// Keyed by path as well: media ids start at 1 in every project.
    cursors: HashMap<(MediaId, PathBuf), Option<CursorEntry>>,
    ring: Option<(ImageData, f32)>,
    luts: HashMap<PathBuf, LutEntry>,
    pub device_frames: DeviceFrameCache,
    pub watermark: WatermarkCache,
}

/// Rounds `value` up to the next quarter octave (steps of about 19 %). Images drawn
/// for a size that changes every frame (a zoom) are then drawn again only every few
/// frames, and never more than a step too large.
pub fn quarter_octave_ceil(value: f32) -> f32 {
    if value.is_nan() || value <= 0.0 || value.is_infinite() {
        return 0.0;
    }
    // A hair below each step so that exact steps stay where they are.
    (((value.log2() - 1e-4) * 4.0).ceil() / 4.0).exp2()
}

fn key(value: impl Hash, bit: u64) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut hasher);
    (hasher.finish() & (bit - 1)) | bit
}

impl SceneCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Only failures observed while building this current scene, including its
    /// actually visited children. A new scene build clears the previous result.
    pub fn lottie_sample_error(&self) -> Option<LottieSampleError> {
        match self.sample_error {
            Some(SceneSampleError::Lottie(error)) => Some(error),
            _ => None,
        }
    }

    /// Any current scene failure, including visited children; inspect before render.
    pub fn sample_error(&self) -> Option<SceneSampleError> {
        self.sample_error
    }

    pub(crate) fn begin_scene(&mut self) {
        self.sample_error = None;
        self.svg_rasters.begin_scene();
    }

    pub(crate) fn record_lottie_sample_error(&mut self, error: LottieSampleError) {
        self.record_sample_error(error.into());
    }

    pub(crate) fn record_sample_error(&mut self, error: SceneSampleError) {
        self.sample_error.get_or_insert(error);
    }

    /// Constrain media rasters to the device that will render this cached scene.
    pub fn set_max_texture_dimension(&mut self, limit: u32) {
        self.max_texture_dimension = Some(limit);
        self.matte_media.set_max_texture_dimension(limit);
    }

    pub(crate) fn max_texture_dimension(&self) -> u32 {
        self.max_texture_dimension
            .unwrap_or(crate::media_demand::MAX_EDGE)
    }

    /// The loaded cursor file `path` of a recording (loaded on first use; unreadable
    /// files are remembered as missing).
    fn cursor_entry(&mut self, media: MediaId, path: &Path) -> Option<&mut CursorEntry> {
        self.cursors
            .entry((media, path.to_owned()))
            .or_insert_with(|| match CursorTrack::load(path) {
                Ok(track) if !track.samples.is_empty() => Some(CursorEntry {
                    track: Arc::new(track),
                    images: HashMap::new(),
                }),
                Ok(_) => None,
                Err(err) => {
                    log::warn!("cursor data {} unavailable: {err}", path.display());
                    None
                }
            })
            .as_mut()
    }

    /// The cursor file of a recording (loaded on first use; unreadable files are
    /// remembered as missing).
    pub fn cursor_track(&mut self, media: MediaId, path: &Path) -> Option<Arc<CursorTrack>> {
        self.cursor_entry(media, path)
            .map(|entry| entry.track.clone())
    }

    /// Materialize source-time edits once per clip edit. Recorded shape/visibility
    /// events and click times survive deleted or straightened position samples.
    pub fn edited_cursor_track(
        &mut self,
        clip: ct_model::ClipId,
        media: MediaId,
        path: &Path,
        edits: &ct_model::cursor_edit::CursorPathEdits,
    ) -> Option<Arc<CursorTrack>> {
        if edits.is_empty() {
            return self.cursor_track(media, path);
        }
        self.resolve_cursor(clip, media, path, edits)
            .map(|entry| entry.track.clone())
    }

    pub fn cursor_control_points(
        &mut self,
        clip: ct_model::ClipId,
        media: MediaId,
        path: &Path,
        edits: &ct_model::cursor_edit::CursorPathEdits,
    ) -> Option<Arc<Vec<ct_model::cursor::CursorSample>>> {
        self.resolve_cursor(clip, media, path, edits)
            .map(|entry| entry.controls.clone())
    }

    fn resolve_cursor(
        &mut self,
        clip: ct_model::ClipId,
        media: MediaId,
        path: &Path,
        edits: &ct_model::cursor_edit::CursorPathEdits,
    ) -> Option<&EditedCursor> {
        let original = self.cursor_track(media, path)?;
        let key = (clip, media, path.to_owned());
        if self
            .edited_cursors
            .get(&key)
            .is_none_or(|saved| &saved.edits != edits)
        {
            self.edited_cursors.insert(
                key.clone(),
                EditedCursor {
                    edits: edits.clone(),
                    controls: Arc::new(edits.control_points(&original)),
                    track: if edits.is_empty() {
                        original
                    } else {
                        Arc::new(edits.apply(&original))
                    },
                },
            );
        }
        self.edited_cursors.get(&key)
    }

    /// Texture of cursor shape `image` in the cursor file `path` of a recording
    /// (straight alpha).
    pub fn cursor_image(&mut self, media: MediaId, path: &Path, image: u32) -> Option<ImageData> {
        let entry = self.cursor_entry(media, path)?;
        if let Some(data) = entry.images.get(&image) {
            return Some(data.clone());
        }
        let shape = entry.track.images.get(&image)?;
        let data = ImageData {
            // The path keeps the shapes of different recordings apart in the
            // compositor's texture cache too.
            key: key((media, path, image), CURSOR_KEY_BIT),
            // The file may hold other shapes when a later cache (the next project)
            // loads it again.
            serial: ImageData::next_serial(),
            width: shape.width,
            height: shape.height,
            rgba: Arc::new(shape.rgba.clone()),
        };
        entry.images.insert(image, data.clone());
        Some(data)
    }

    /// The LUT file `path`, read on first use and again whenever its modification time
    /// changes (so an edited file shows up without reopening the project).
    fn lut_entry(&mut self, path: &Path) -> &LutEntry {
        let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        let stale = self
            .luts
            .get(path)
            .is_none_or(|entry| entry.modified != modified);
        if stale {
            let lut = crate::lut::load(path).map(|cube| {
                let rgba = cube
                    .table
                    .iter()
                    .flat_map(|rgb| {
                        let [r, g, b] = rgb.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
                        [r, g, b, 255]
                    })
                    .collect();
                let data = LutData {
                    key: key(path, LUT_KEY_BIT),
                    // A changed file under the same path must be uploaded again.
                    serial: ImageData::next_serial(),
                    size: cube.size,
                    rgba: Arc::new(rgba),
                    domain_min: cube.domain_min,
                    domain_max: cube.domain_max,
                };
                let info = LutInfo {
                    size: cube.size,
                    title: cube.title,
                };
                (data, info)
            });
            if let Err(err) = &lut {
                log::warn!("LUT {} not applied: {err}", path.display());
            }
            self.luts
                .insert(path.to_owned(), LutEntry { modified, lut });
        }
        &self.luts[path]
    }

    /// The LUT in the `.cube` file `path` for the compositor; `None` when the file
    /// cannot be used ([`SceneCache::lut_status`] tells why).
    pub fn lut(&mut self, path: &Path) -> Option<LutData> {
        self.lut_entry(path)
            .lut
            .as_ref()
            .ok()
            .map(|(data, _)| data.clone())
    }

    /// What the `.cube` file `path` holds, or why it cannot be used.
    pub fn lut_status(&mut self, path: &Path) -> Result<LutInfo, LutError> {
        self.lut_entry(path)
            .lut
            .as_ref()
            .map(|(_, info)| info.clone())
            .map_err(Clone::clone)
    }

    /// The click ring image (white, premultiplied) and its margin in raster pixels.
    /// Layers color it through [`ct_render::Layer::fade`], so one raster serves every
    /// ring color.
    pub fn ring(&mut self) -> Option<(ImageData, f32)> {
        if self.ring.is_none() {
            const WHITE: [u8; 4] = [255; 4];
            let annotation = Annotation {
                size: [RING_SIZE, RING_SIZE],
                style: ShapeStyle {
                    fill: None,
                    stroke: Some(Stroke {
                        color: WHITE,
                        width: 7.0,
                        dashed: false,
                    }),
                    corner_radius: 0.0,
                    shadow: None,
                },
                ..Annotation::shape(ShapeKind::Ellipse, WHITE)
            };
            self.ring = ct_draw::rasterize(&annotation, 1.0).map(|raster| {
                (
                    ImageData {
                        key: RING_KEY,
                        // Every cache draws the same pixels: a texture made from
                        // another cache's ring is still right.
                        serial: 1,
                        width: raster.width,
                        height: raster.height,
                        rgba: Arc::new(raster.rgba),
                    },
                    raster.margin,
                )
            });
        }
        self.ring.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn luts_are_reloaded_when_the_file_changes() {
        let dir = std::env::temp_dir().join(format!("ct-lut-cache-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("look.cube");
        let write = |title: &str, size: usize| {
            let mut text = format!(
                "TITLE \"{title}\"
LUT_3D_SIZE {size}
"
            );
            for _ in 0..size.pow(3) {
                text += "0.5 1.5 -1
";
            }
            std::fs::write(&path, text).unwrap();
        };
        let mut cache = SceneCache::new();
        assert_eq!(cache.lut_status(&path), Err(LutError::NotFound));
        assert!(cache.lut(&path).is_none());

        write("first", 2);
        let first = cache.lut(&path).expect("loaded once the file exists");
        assert_eq!(first.size, 2);
        // Out-of-range entries are clamped.
        assert_eq!(&first.rgba[..4], &[128, 255, 0, 255]);
        assert_eq!(cache.lut(&path).unwrap().serial, first.serial, "cached");

        // A rewritten file (with a later modification time) is read again.
        std::thread::sleep(std::time::Duration::from_millis(20));
        write("second", 3);
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(SystemTime::now() + std::time::Duration::from_secs(5))
            .unwrap();
        let second = cache.lut(&path).unwrap();
        assert_eq!((second.key, second.size), (first.key, 3));
        assert_ne!(second.serial, first.serial);
        assert_eq!(
            cache.lut_status(&path),
            Ok(LutInfo {
                size: 3,
                title: Some("second".into())
            })
        );

        std::fs::write(
            &path,
            "LUT_1D_SIZE 16
",
        )
        .unwrap();
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(SystemTime::now() + std::time::Duration::from_secs(10))
            .unwrap();
        assert_eq!(cache.lut_status(&path), Err(LutError::OneDimensional));
        assert!(cache.lut(&path).is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn sizes_round_up_to_quarter_octaves() {
        assert_eq!(quarter_octave_ceil(1.0), 1.0);
        assert_eq!(quarter_octave_ceil(2.0), 2.0);
        let step = 2f32.powf(0.25);
        assert!((quarter_octave_ceil(1.01) - step).abs() < 1e-5);
        assert!((quarter_octave_ceil(step * 0.999) - step).abs() < 1e-5);
        assert!((quarter_octave_ceil(0.3) - 2f32.powf(-1.5)).abs() < 1e-5);
        assert_eq!(quarter_octave_ceil(0.0), 0.0);
        assert_eq!(quarter_octave_ceil(f32::NAN), 0.0);
    }

    #[test]
    fn the_ring_is_one_white_raster() {
        let mut cache = SceneCache::new();
        let (ring, margin) = cache.ring().unwrap();
        assert!(margin > 0.0);
        let (again, _) = cache.ring().unwrap();
        assert_eq!((again.key, again.serial), (ring.key, ring.serial));
        // Premultiplied white: every channel equals the coverage, so `fade` can set
        // the color without changing the shape.
        let (pixels, rest) = ring.rgba.as_chunks::<4>();
        assert!(rest.is_empty());
        assert!(pixels.iter().any(|p| p[3] == 255), "opaque stroke");
        assert!(pixels.iter().any(|p| p[3] == 0), "transparent centre");
        assert!(
            pixels
                .iter()
                .all(|&[r, g, b, a]| r == a && g == a && b == a)
        );
    }
}
