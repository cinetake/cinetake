//! Device frames around clips: drawn once per design and size, shared by all clips.
//!
//! A clip in a device frame is shown on the device's screen. The device is drawn over
//! the clip, so its bezel covers the clip's edge and whatever reaches past the screen
//! (the cursor). The clip takes the screen opening's corner radius, and the clip's
//! rounded corners round the opening, so no corner of the clip lies under the bezel
//! or leaves a gap in it. The clip's shadow and glow belong to the whole device: its
//! outline with the screen filled casts them from under the clip, leaving the screen
//! out (see `frame_layers`). Below full opacity the device, the clip and its cursor
//! fade as one picture (see `fade_as_one`).

use std::collections::HashMap;
use std::sync::Arc;

use ct_model::effects::{DeviceFrame, DeviceKind};
use ct_model::{Clip, ClipId, Project};
use ct_render::{Affine2, ImageData, Layer, LayerContent, LayerGroup};

use crate::composition::{Placement, base_size, sub_rect};
use crate::scene_cache::quarter_octave_ceil;

/// Texture keys of device frames (annotations use bit 62, cursors 61, the ring 60).
const KEY_BIT: u64 = 1 << 59;
/// Animated crops replace their previous GPU picture, identified by scoped clip.
/// The highest set bit distinguishes these keys from shared static frame images.
const ANIMATED_KEY_BIT: u64 = 1 << 56;
/// Frames an unused image is kept.
const EVICT_AFTER_FRAMES: u64 = 120;
/// Images kept at most: a zoom passes through a few sizes, and every design and
/// finish on screen needs one.
const MAX_ENTRIES: usize = 8;
/// Pixel memory kept at most (a frame around a 4K screen alone takes about 40 MB).
const MAX_BYTES: usize = 160 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    kind: DeviceKind,
    light: bool,
    /// Screen size the image is drawn for (after ct-draw's size limit).
    screen: [u32; 2],
    /// Corner radius of the screen opening in whole pixels of that size.
    radius: u32,
}

/// A drawn frame: its texture and the screen inside it in texture coordinates
/// (`[u0, v0, u1, v1]`).
#[derive(Debug, Clone)]
pub struct FrameImage {
    pub image: ImageData,
    pub screen: [f32; 4],
    /// The device with its screen filled (once asked for): the outline that casts the
    /// clip's shadow and glow.
    pub silhouette: Option<ImageData>,
}

struct Entry {
    image: Option<FrameImage>,
    last_used: u64,
}

#[derive(Default)]
pub struct DeviceFrameCache {
    entries: HashMap<Key, Entry>,
    frame: u64,
}

impl DeviceFrameCache {
    /// The frame of `frame`'s design around a screen of `screen` target pixels, its
    /// corners rounded by `corner` of those pixels where that is more than the design's
    /// own, with its silhouette if `silhouette` is set. Sizes should be quantized by
    /// the caller; ct-draw limits huge ones.
    pub fn image(
        &mut self,
        frame: DeviceFrame,
        screen: [f32; 2],
        corner: f32,
        silhouette: bool,
    ) -> Option<FrameImage> {
        let size = ct_draw::device_screen_size(frame.kind, screen);
        // The radius as drawn: scaled along with a limited screen. Every corner smaller
        // than the design's gives the same image.
        let requested = screen.map(|v| if v.is_finite() { v.max(1.0) } else { 1.0 });
        let drawn = size.map(|v| v as f32);
        let corner = corner * drawn[0].min(drawn[1]) / requested[0].min(requested[1]);
        let key = Key {
            kind: frame.kind,
            light: frame.light,
            screen: size,
            radius: ct_draw::device_screen_radius(frame.kind, drawn, corner).round() as u32,
        };
        let now = self.frame;
        let entry = self.entries.entry(key).or_insert_with(|| Entry {
            image: ct_draw::draw_device(key.kind, key.light, drawn, key.radius as f32).map(
                |raster| {
                    let (w, h) = (raster.width as f32, raster.height as f32);
                    let [x, y, sw, sh] = raster.screen;
                    FrameImage {
                        image: ImageData {
                            key: hash_key(&key, false),
                            serial: ImageData::next_serial(),
                            width: raster.width,
                            height: raster.height,
                            rgba: Arc::new(raster.rgba),
                        },
                        screen: [x / w, y / h, (x + sw) / w, (y + sh) / h],
                        silhouette: None,
                    }
                },
            ),
            last_used: now,
        });
        entry.last_used = now;
        if silhouette
            && let Some(image) = &mut entry.image
            && image.silhouette.is_none()
        {
            image.silhouette = Some(fill_screen(&image.image, image.screen, &key));
        }
        let image = entry.image.clone();
        // Least recently used first; the new image always stays.
        while self.entries.len() > MAX_ENTRIES || self.bytes() > MAX_BYTES {
            let Some(oldest) = self
                .entries
                .iter()
                .filter(|(k, _)| **k != key)
                .min_by_key(|(_, e)| e.last_used)
                .map(|(k, _)| *k)
            else {
                break;
            };
            self.entries.remove(&oldest);
        }
        image
    }

    fn bytes(&self) -> usize {
        self.entries
            .values()
            .filter_map(|e| e.image.as_ref())
            .flat_map(|i| std::iter::once(&i.image).chain(&i.silhouette))
            .map(|i| i.rgba.len())
            .sum()
    }

    /// Call once per rendered frame; forgets images no longer shown.
    pub fn end_frame(&mut self) {
        self.frame += 1;
        let frame = self.frame;
        self.entries
            .retain(|_, e| frame.saturating_sub(e.last_used) <= EVICT_AFTER_FRAMES);
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn hash_key(key: &Key, silhouette: bool) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (key, silhouette).hash(&mut hasher);
    (hasher.finish() & (KEY_BIT - 1)) | KEY_BIT
}

/// The device `image` with its `screen` (texture coordinates) filled: opaque black,
/// though only its outline is used.
fn fill_screen(image: &ImageData, [u0, v0, u1, v1]: [f32; 4], key: &Key) -> ImageData {
    let (w, h) = (image.width as usize, image.height as usize);
    // The screen lies on whole pixels of the image.
    let x = |u: f32| ((u * w as f32).round().max(0.0) as usize).min(w);
    let y = |v: f32| ((v * h as f32).round().max(0.0) as usize).min(h);
    let ([x0, x1], [y0, y1]) = ([x(u0), x(u1)], [y(v0), y(v1)]);
    let mut rgba = image.rgba.as_ref().clone();
    for row in rgba.chunks_exact_mut(w * 4).take(y1).skip(y0) {
        for px in row[x0 * 4..x1 * 4].as_chunks_mut::<4>().0 {
            *px = [0, 0, 0, 255];
        }
    }
    ImageData {
        key: hash_key(key, true),
        serial: ImageData::next_serial(),
        width: image.width,
        height: image.height,
        rgba: Arc::new(rgba),
    }
}

/// The device frame `clip` is shown in, if one is drawn: only pictures and color areas
/// get one (like the other visual effects).
pub fn drawn_frame(clip: &Clip) -> Option<DeviceFrame> {
    clip.effects
        .device_frame
        .filter(|_| crate::layer_style::has_visual_effects(&clip.source))
}

/// The clip's own crop: the device's screen shows that part (wipes cut only the clip,
/// so the device stays whole while its screen changes). `None` when nothing is left.
fn own_crop(pl: &Placement) -> Option<[f32; 4]> {
    let crop = pl.own_crop;
    let [l, t, r, b] = crop;
    (1.0 - l - r >= 1e-3 && 1.0 - t - b >= 1e-3).then_some(crop)
}

/// The device's screen on the canvas for `clip` at `pl` (as a layer transform).
fn screen_rect(pl: &Placement) -> Option<Affine2> {
    let [l, t, r, b] = own_crop(pl)?;
    Some(sub_rect(&pl.full_transform, [l, t, 1.0 - r, 1.0 - b]))
}

/// Lengths of a transform's u and v edges.
fn edges(t: &Affine2) -> [f32; 2] {
    [t.a.hypot(t.b), t.c.hypot(t.d)]
}

/// The clip's rounded corners in canvas pixels at scale 1.
fn clip_corner(clip: &Clip) -> f32 {
    clip.effects.corners.map_or(0.0, |c| c.radius.max(0.0))
}

/// Corner radius of the screen opening around `clip` at `pl`, in canvas pixels: the
/// design's own, or the clip's rounded corners where they are larger. The clip takes
/// it as its own corner radius, so that none of it lies under the bezel's corners.
pub(crate) fn screen_radius(clip: &Clip, frame: DeviceFrame, pl: &Placement) -> f32 {
    screen_rect(pl).map_or(0.0, |screen| {
        ct_draw::device_screen_radius(frame.kind, edges(&screen), clip_corner(clip) * pl.scale)
    })
}

/// The whole device around `clip` (shown in `frame` at `pl`) on the canvas, as a layer
/// transform: the rectangle that selects the clip.
pub fn device_rect(_clip: &Clip, frame: DeviceFrame, pl: &Placement) -> Option<Affine2> {
    let screen = screen_rect(pl)?;
    let [w, h] = edges(&screen);
    if !(w > 0.0 && h > 0.0) {
        return None;
    }
    let [l, t, r, b] = ct_draw::device_margins(frame.kind, [w, h]);
    Some(sub_rect(
        &screen,
        [-l / w, -t / h, 1.0 + r / w, 1.0 + b / h],
    ))
}

/// The layers of a clip's device frame.
pub(crate) struct FrameLayers {
    /// The clip's shadow and glow cast by the device's silhouette (its screen filled),
    /// drawn under the clip without the silhouette itself; they leave the screen out,
    /// and the device over the clip covers them on its body. `None` without either.
    pub under: Option<Layer>,
    /// The device drawn over the clip and its cursor: its screen is transparent, and
    /// the bezel covers the clip's edge and whatever reaches past the screen.
    pub over: Layer,
}

/// The device frame around `clip` (placed at `pl`), drawn for `pixel_scale` target
/// pixels per canvas pixel. The screen covers the clip's rectangle with its own crop.
pub(crate) fn frame_layers(
    project: &Project,
    clip: &Clip,
    runtime_id: ClipId,
    frame: DeviceFrame,
    pl: &Placement,
    pixel_scale: f32,
    cache: &mut DeviceFrameCache,
) -> Option<FrameLayers> {
    let [l, t, r, b] = own_crop(pl)?;
    let screen = screen_rect(pl)?;
    // Drawn for the clip's size at scale 1 times a quantized display scale, so a zoom
    // reuses each image for a while.
    let fitted = base_size(project, clip)?;
    let unscaled = [fitted[0] * (1.0 - l - r), fitted[1] * (1.0 - t - b)];
    let scale = quarter_octave_ceil(pl.scale * pixel_scale).clamp(1.0 / 16.0, 16.0);
    let style = crate::layer_style::device_style(clip, pl);
    let drawn = cache.image(
        frame,
        unscaled.map(|v| v * scale),
        clip_corner(clip) * scale,
        style.is_some(),
    )?;
    // The frame image's unit square, placed so that its screen lands on the clip.
    let [u0, v0, u1, v1] = drawn.screen;
    let (du, dv) = ((u1 - u0).max(1e-6), (v1 - v0).max(1e-6));
    let [tx, ty] = screen.apply(-u0 / du, -v0 / dv);
    let transform = Affine2 {
        a: screen.a / du,
        b: screen.b / du,
        c: screen.c / dv,
        d: screen.d / dv,
        tx,
        ty,
    };
    let device = |image: &ImageData, silhouette: bool| {
        let mut image = image.clone();
        // The raster changes under ancestor cameras too, even if this timeline
        // has no camera of its own. Scoped identities bound GPU slots per clip.
        {
            use std::hash::{Hash, Hasher};
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            (runtime_id, silhouette).hash(&mut hash);
            image.key = (hash.finish() & (ANIMATED_KEY_BIT - 1)) | ANIMATED_KEY_BIT;
        }
        let content = LayerContent::PremultipliedImage(image);
        let mut layer = Layer::new(content, transform);
        layer.opacity = pl.opacity;
        layer.fade = pl.fade;
        layer
    };
    let under = style
        .zip(drawn.silhouette.as_ref())
        .map(|(mut style, silhouette)| {
            style.knockout = Some(drawn.screen);
            let mut layer = device(silhouette, true);
            layer.style = Some(style);
            layer
        });
    Some(FrameLayers {
        under,
        over: device(&drawn.image, false),
    })
}

/// Makes the layers of a framed clip (the shadow and glow under it, the clip, its
/// cursor and the device over it) fade as one picture with `opacity`, the clip's: the
/// bezel keeps covering the clip's edge, the cursor past the screen and the shadow and
/// glow under the device, as at full opacity. The layers' opacities become relative to
/// the group's. Nothing changes at full opacity.
pub(crate) fn fade_as_one(clip: &Clip, opacity: f32, layers: &mut [Layer]) {
    if opacity >= 1.0 {
        return;
    }
    let opacity = opacity.max(0.0);
    let group = LayerGroup {
        id: clip.id.0,
        opacity,
    };
    for layer in layers {
        if opacity > 0.0 {
            layer.opacity = (layer.opacity / opacity).min(1.0);
        }
        layer.group = Some(group);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_are_shared_and_bounded() {
        let mut cache = DeviceFrameCache::default();
        let laptop = DeviceFrame::default();
        let first = cache.image(laptop, [400.0, 225.0], 0.0, false).unwrap();
        let again = cache.image(laptop, [400.0, 225.0], 0.0, false).unwrap();
        assert_eq!(
            (again.image.key, again.image.serial),
            (first.image.key, first.image.serial)
        );
        let light = cache.image(
            DeviceFrame {
                light: true,
                ..laptop
            },
            [400.0, 225.0],
            0.0,
            false,
        );
        assert_ne!(light.unwrap().image.key, first.image.key);
        // The screen lies inside the image.
        let [u0, v0, u1, v1] = first.screen;
        assert!(0.0 < u0 && u0 < u1 && u1 < 1.0 && 0.0 < v0 && v0 < v1 && v1 < 1.0);

        for i in 0..20 {
            cache.image(laptop, [100.0 + i as f32, 100.0], 0.0, false);
        }
        assert_eq!(cache.len(), MAX_ENTRIES);
        // Large images (and their silhouettes) are bounded by their memory as well; the
        // newest stays.
        let mut newest = None;
        for i in 0..5 {
            cache.end_frame();
            newest = cache.image(laptop, [3840.0 + i as f32, 2160.0], 0.0, true);
        }
        assert!(cache.bytes() <= MAX_BYTES, "{} bytes", cache.bytes());
        assert!(cache.len() < 4, "{} images", cache.len());
        let again = cache.image(laptop, [3844.0, 2160.0], 0.0, false).unwrap();
        assert_eq!(again.image.serial, newest.unwrap().image.serial);
        for _ in 0..=EVICT_AFTER_FRAMES {
            cache.end_frame();
        }
        assert!(cache.is_empty());
    }

    #[test]
    fn rounded_screens_get_their_own_images() {
        let mut cache = DeviceFrameCache::default();
        let serial = |cache: &mut DeviceFrameCache, kind, corner| {
            let frame = DeviceFrame { kind, light: false };
            cache
                .image(frame, [600.0, 400.0], corner, false)
                .unwrap()
                .image
                .serial
        };
        let square = serial(&mut cache, DeviceKind::Laptop, 0.0);
        let rounded = serial(&mut cache, DeviceKind::Laptop, 24.0);
        assert_ne!(square, rounded);
        assert_eq!(serial(&mut cache, DeviceKind::Laptop, 24.2), rounded);
        // A phone's screen is rounded by 28 px already: smaller corners change nothing.
        let phone = serial(&mut cache, DeviceKind::Phone, 0.0);
        assert_eq!(serial(&mut cache, DeviceKind::Phone, 20.0), phone);
        assert_ne!(serial(&mut cache, DeviceKind::Phone, 40.0), phone);
    }

    #[test]
    fn silhouettes_fill_the_screen_once() {
        let mut cache = DeviceFrameCache::default();
        let phone = DeviceFrame {
            kind: DeviceKind::Phone,
            light: false,
        };
        let plain = cache.image(phone, [300.0, 600.0], 0.0, false).unwrap();
        assert!(plain.silhouette.is_none(), "made only when asked for");
        let framed = cache.image(phone, [300.0, 600.0], 0.0, true).unwrap();
        assert_eq!(framed.image.serial, plain.image.serial, "the same frame");
        let silhouette = framed.silhouette.unwrap();
        assert_ne!(silhouette.key, framed.image.key);
        let again = cache.image(phone, [300.0, 600.0], 0.0, false).unwrap();
        assert_eq!(again.silhouette.unwrap().serial, silhouette.serial);

        let image = &framed.image;
        let alpha =
            |data: &ImageData, x: u32, y: u32| data.rgba[((y * data.width + x) * 4 + 3) as usize];
        let [u0, v0, u1, v1] = framed.screen;
        let px = |u: f32, v: f32| {
            (
                (u * image.width as f32) as u32,
                (v * image.height as f32) as u32,
            )
        };
        // The screen is transparent in the frame and opaque in the silhouette, up to
        // its edge and in its rounded corner (the bezel's); the body and what is beside
        // it stay as they are.
        let (cx, cy) = px((u0 + u1) / 2.0, (v0 + v1) / 2.0);
        let (corner_x, corner_y) = px(u0, v0);
        for (x, y) in [(cx, cy), (cx, corner_y + 2), (corner_x + 2, cy)] {
            assert_eq!(alpha(image, x, y), 0, "screen at {x},{y}");
            assert_eq!(alpha(&silhouette, x, y), 255, "filled at {x},{y}");
        }
        assert_eq!(alpha(image, corner_x + 2, corner_y + 2), 255, "rounded off");
        assert_eq!(alpha(&silhouette, corner_x + 2, corner_y + 2), 255);
        for (x, y) in [(cx, corner_y - 4), (1, 1), (cx, image.height - 1)] {
            let i = ((y * image.width + x) * 4) as usize;
            assert_eq!(
                silhouette.rgba[i..i + 4],
                image.rgba[i..i + 4],
                "unchanged at {x},{y}"
            );
        }
    }
}
